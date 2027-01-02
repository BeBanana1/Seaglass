//! Decoding of `playbackinfopostpaywall` manifests and DRM detection.
//!
//! Spike finding: the MPD always declares `xmlns:cenc`, even in the clear. Only the
//! elements and attributes below signal real encryption.

use base64::Engine;
use serde::Deserialize;

use super::models::StreamSource;
use super::{Result, TidalError};

const MPD_MIME: &str = "application/dash+xml";
const BTS_MIME: &str = "application/vnd.tidal.bts";

/// Elements of an encrypted MPD, in lowercase.
const MPD_DRM_ELEMENTS: [&str; 2] = ["contentprotection", "pssh"];

/// Looked for anywhere in the lowercase manifest.
const MPD_DRM_MARKERS: [&str; 2] = [
    "default_kid",
    "edef8ba9-79d6-4ace-a3c8-27dcd51d21ed", // Widevine system UUID
];

/// Other ways than `SegmentTemplate` to give the segments of a stream, or the manifest itself. TIDAL
/// uses none of them: refused, since what they point to would be played without being inspected
/// (#533). So is `xlink:href`, which loads a part of the manifest from elsewhere.
const MPD_UNINSPECTED: [&str; 4] = ["baseurl", "segmentlist", "segmentbase", "location"];

/// MP4 boxes found in an encrypted (CENC) initialization segment.
const INIT_DRM_BOXES: [&str; 4] = ["pssh", "tenc", "sinf", "enca"];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BtsManifest {
    mime_type: Option<String>,
    codecs: Option<String>,
    encryption_type: Option<String>,
    urls: Vec<String>,
}

pub struct Decoded {
    pub source: StreamSource,
    pub codec: String,
    /// URLs of the DASH initialization segments, to inspect before playback: at least one for an
    /// MPD, none for a BTS manifest.
    pub init_urls: Vec<String>,
    /// Average bitrate declared by the MPD (`bandwidth`), in kbps (gitea#3). Absent from BTS
    /// manifests.
    pub bitrate: Option<u32>,
}

pub fn decode(mime: &str, manifest_b64: &str) -> Result<Decoded> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(manifest_b64)
        .map_err(|e| TidalError::Decode(format!("base64 manifest: {e}")))?;
    let text =
        String::from_utf8(bytes).map_err(|e| TidalError::Decode(format!("UTF-8 manifest: {e}")))?;

    if mime.starts_with(MPD_MIME) {
        let lower = text.to_ascii_lowercase();
        let element = MPD_DRM_ELEMENTS.iter().find(|n| has_element(&lower, n));
        let marker = || MPD_DRM_MARKERS.iter().find(|m| lower.contains(**m));
        if let Some(found) = element.or_else(marker) {
            return Err(TidalError::Drm((*found).to_owned()));
        }
        if let Some(name) = MPD_UNINSPECTED.iter().find(|n| has_element(&lower, n)) {
            return Err(TidalError::Decode(format!("MPD manifest with a {name}")));
        }
        if lower.contains(":href") {
            return Err(TidalError::Decode(
                "MPD manifest with an external part".into(),
            ));
        }
        let codec = xml_attr(&text, "codecs").unwrap_or_else(|| "?".to_owned());
        let init_urls: Vec<String> = xml_attrs(&text, "initialization").collect();
        // Without one for each template, some segments could not be inspected for encryption (#533).
        let complete = elements(&lower, "segmenttemplate")
            .all(|tag| xml_attr(tag, "initialization").is_some());
        if init_urls.is_empty() || !complete {
            return Err(TidalError::Decode(
                "MPD manifest without an initialization segment".into(),
            ));
        }
        let media_urls: Vec<String> = xml_attrs(&text, "media").collect();
        if !init_urls.iter().chain(&media_urls).all(|u| is_https_url(u)) {
            return Err(TidalError::Decode("MPD manifest URL is not https".into()));
        }
        let bitrate = xml_attr(&text, "bandwidth")
            .and_then(|b| b.parse::<u64>().ok())
            .and_then(|bps| u32::try_from((bps + 500) / 1000).ok());
        Ok(Decoded {
            source: StreamSource::Dash(text),
            codec,
            init_urls,
            bitrate,
        })
    } else if mime.starts_with(BTS_MIME) {
        let bts: BtsManifest = serde_json::from_str(&text)
            .map_err(|e| TidalError::Decode(format!("BTS manifest: {e}")))?;
        match bts.encryption_type.as_deref() {
            None | Some("NONE") => {}
            Some(other) => return Err(TidalError::Drm(other.to_owned())),
        }
        let url = bts
            .urls
            .into_iter()
            .next()
            .ok_or_else(|| TidalError::Decode("BTS manifest without a URL".into()))?;
        // Handed to mpv / Media3 as is: only an encrypted stream, never `file://`, a local
        // path or plain HTTP (#270). The e2e fixtures use `https://` too.
        if !is_https_url(&url) {
            return Err(TidalError::Decode("BTS manifest URL is not https".into()));
        }
        Ok(Decoded {
            source: StreamSource::Direct(url),
            codec: bts.codecs.or(bts.mime_type).unwrap_or_else(|| "?".into()),
            init_urls: Vec::new(),
            bitrate: None,
        })
    } else {
        Err(TidalError::UnsupportedStream(mime.to_owned()))
    }
}

fn is_https_url(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| u.scheme() == "https" && u.host().is_some())
}

/// Returns the encryption box found in an initialization segment, if any.
pub fn find_init_drm_box(init: &[u8]) -> Option<&'static str> {
    INIT_DRM_BOXES
        .into_iter()
        .find(|b| init.windows(4).any(|w| w == b.as_bytes()))
}

/// Whether `lower`, in lowercase, has an element `name`, whatever its namespace prefix.
fn has_element(lower: &str, name: &str) -> bool {
    elements(lower, name).next().is_some()
}

/// Opening tags of the elements `name` of `lower`, in lowercase, whatever their namespace prefix:
/// from the name to the end of the tag. The name must be whole, and its prefix follow a `<`: signed
/// URLs hold about anything.
fn elements<'a>(lower: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    lower.match_indices(name).filter_map(move |(at, _)| {
        let start = lower[..at].rfind('<')? + 1;
        let prefix = &lower[start..at];
        let prefixed = prefix.strip_suffix(':').is_some_and(|p| {
            !p.is_empty() && !p.contains(|c: char| c.is_whitespace() || "/:\"'=".contains(c))
        });
        let tag = &lower[at..];
        let whole = tag[name.len()..].starts_with([' ', '\t', '\r', '\n', '/', '>']);
        ((prefix.is_empty() || prefixed) && whole)
            .then(|| &tag[..tag.find('>').unwrap_or(tag.len())])
    })
}

/// First value of an XML attribute.
fn xml_attr(xml: &str, name: &str) -> Option<String> {
    xml_attrs(xml, name).next()
}

/// Minimal read of every XML attribute `name`, in either kind of quotes, `&amp;` entities decoded.
fn xml_attrs<'a>(xml: &'a str, name: &'a str) -> impl Iterator<Item = String> + 'a {
    xml.match_indices(name).filter_map(move |(at, _)| {
        if !xml[..at].ends_with([' ', '\t', '\r', '\n']) {
            return None;
        }
        let rest = xml[at + name.len()..].trim_start().strip_prefix('=')?;
        let rest = rest.trim_start();
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let value = &rest[1..];
        Some(value[..value.find(quote)?].replace("&amp;", "&"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b64(s: &str) -> String {
        base64::engine::general_purpose::STANDARD.encode(s)
    }

    const CLEAR_MPD: &str = r#"<?xml version='1.0' encoding='UTF-8'?><MPD xmlns="urn:mpeg:dash:schema:mpd:2011" xmlns:cenc="urn:mpeg:cenc:2013"><Period><AdaptationSet><Representation id="FLAC,44100,24" codecs="flac" bandwidth="892938" audioSamplingRate="44100"><SegmentTemplate initialization="https://x/0.mp4?a=1&amp;b=2" media="https://x/$Number$.mp4"/></Representation></AdaptationSet></Period></MPD>"#;

    #[test]
    fn cenc_namespace_alone_is_not_drm() {
        let d = decode(MPD_MIME, &b64(CLEAR_MPD)).unwrap();
        assert_eq!(d.codec, "flac");
        assert_eq!(d.init_urls, ["https://x/0.mp4?a=1&b=2"]);
        assert_eq!(d.bitrate, Some(893), "bandwidth in bit/s, rounded to kbps");
        assert!(matches!(d.source, StreamSource::Dash(_)));
    }

    #[test]
    fn mpd_non_https_urls_are_rejected() {
        for bad in ["http://x/0.mp4", "file:///C:/0.mp4", "//x/0.mp4"] {
            let mpd = CLEAR_MPD.replace("https://x/0.mp4", bad);
            assert!(
                matches!(decode(MPD_MIME, &b64(&mpd)), Err(TidalError::Decode(_))),
                "init {bad}"
            );
            let mpd = CLEAR_MPD.replace("https://x/$Number$.mp4", bad);
            assert!(
                matches!(decode(MPD_MIME, &b64(&mpd)), Err(TidalError::Decode(_))),
                "media {bad}"
            );
        }
    }

    /// Another way of writing the same XML does not skip the checks (#533).
    #[test]
    fn every_initialization_segment_is_found_and_checked() {
        for attribute in [
            "\n\tinitialization='https://x/0.mp4?a=1&amp;b=2'",
            " initialization = \"https://x/0.mp4?a=1&amp;b=2\"",
        ] {
            let mpd = CLEAR_MPD.replace(
                r#" initialization="https://x/0.mp4?a=1&amp;b=2""#,
                attribute,
            );
            let d = decode(MPD_MIME, &b64(&mpd)).unwrap();
            assert_eq!(d.init_urls, ["https://x/0.mp4?a=1&b=2"], "{attribute}");
            let plain = mpd.replace("https://x/0.mp4", "http://x/0.mp4");
            assert!(matches!(
                decode(MPD_MIME, &b64(&plain)),
                Err(TidalError::Decode(_))
            ));
        }

        let second = |init: &str| {
            let other = format!(
                r#"<Representation><SegmentTemplate initialization="{init}" media="https://x/$Number$.mp4"/></Representation></AdaptationSet>"#
            );
            decode(
                MPD_MIME,
                &b64(&CLEAR_MPD.replace("</AdaptationSet>", &other)),
            )
        };
        let both = second("https://x/1.mp4").unwrap().init_urls;
        assert_eq!(both, ["https://x/0.mp4?a=1&b=2", "https://x/1.mp4"]);
        assert!(matches!(
            second("http://x/1.mp4"),
            Err(TidalError::Decode(_))
        ));
    }

    /// What could not be inspected is not played (#533).
    #[test]
    fn an_mpd_that_cannot_be_inspected_is_refused() {
        let without = CLEAR_MPD.replace(" initialization=", " other=");
        let base = CLEAR_MPD.replace("<Period>", "<BaseURL>https://x/</BaseURL><Period>");
        let list = CLEAR_MPD.replace("<Representation", "<d:SegmentList/><Representation");
        let location = CLEAR_MPD.replace("<Period>", "<Location>https://x/</Location><Period>");
        let linked = CLEAR_MPD.replace("<Period>", r#"<Period xlink:href="https://x/p">"#);
        // A second stream, whose own initialization segment is missing.
        let partly = CLEAR_MPD.replace(
            "</AdaptationSet>",
            r#"<Representation><SegmentTemplate media="https://x/b$Number$.mp4"/></Representation></AdaptationSet>"#,
        );
        for mpd in [without, base, list, location, linked, partly] {
            assert!(
                matches!(decode(MPD_MIME, &b64(&mpd)), Err(TidalError::Decode(_))),
                "{mpd}"
            );
        }
    }

    /// Only elements count, not the same letters in a signed URL.
    #[test]
    fn a_url_is_not_taken_for_an_element() {
        let url = "https://x/0.mp4?a=:pssh/:baseurl/x:contentprotection/";
        let mpd = CLEAR_MPD.replace("https://x/0.mp4?a=1", url);
        assert!(decode(MPD_MIME, &b64(&mpd)).is_ok());
    }

    #[test]
    fn content_protection_is_drm_however_it_is_written() {
        for element in [
            "<c:pssh>AAAA</c:pssh>",
            "<pssh\n>AAAA</pssh>",
            "<mpd:ContentProtection/>",
            r#"<Other id="EDEF8BA9-79D6-4ACE-A3C8-27DCD51D21ED"/>"#,
            r#"<Other c:default_KID="0"/>"#,
        ] {
            let mpd = CLEAR_MPD.replace("<Representation", &format!("{element}<Representation"));
            assert!(
                matches!(decode(MPD_MIME, &b64(&mpd)), Err(TidalError::Drm(_))),
                "{element}"
            );
        }
    }

    #[test]
    fn content_protection_is_drm() {
        let mpd = CLEAR_MPD.replace(
            "<Representation",
            r#"<ContentProtection schemeIdUri="urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed"/><Representation"#,
        );
        assert!(matches!(
            decode(MPD_MIME, &b64(&mpd)),
            Err(TidalError::Drm(_))
        ));
    }

    #[test]
    fn bts_clear_and_encrypted() {
        let clear = r#"{"mimeType":"audio/mp4","codecs":"mp4a.40.2","encryptionType":"NONE","urls":["https://x/a.m4a"]}"#;
        let d = decode(BTS_MIME, &b64(clear)).unwrap();
        assert!(matches!(d.source, StreamSource::Direct(u) if u == "https://x/a.m4a"));
        assert_eq!(d.bitrate, None);

        for url in [
            "http://x/a.m4a",
            "file:///C:/a.m4a",
            "C:/a.m4a",
            "//x/a.m4a",
        ] {
            let other = clear.replace("https://x/a.m4a", url);
            assert!(
                matches!(decode(BTS_MIME, &b64(&other)), Err(TidalError::Decode(_))),
                "{url}"
            );
        }

        let enc = clear.replace("\"NONE\"", "\"OLD_AES\"");
        assert!(matches!(
            decode(BTS_MIME, &b64(&enc)),
            Err(TidalError::Drm(_))
        ));
    }

    #[test]
    fn unknown_mime_is_rejected() {
        assert!(matches!(
            decode("application/vnd.tidal.emu", &b64("{}")),
            Err(TidalError::UnsupportedStream(_))
        ));
    }

    #[test]
    fn init_segment_boxes() {
        assert_eq!(find_init_drm_box(b"\0\0\0\x20ftypiso6moov"), None);
        assert_eq!(find_init_drm_box(b"....moov....pssh...."), Some("pssh"));
    }
}
