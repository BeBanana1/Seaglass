// Shared formatting: durations, signal path verdicts, keys, subtitles.

import { num } from "./state.svelte";

export const fr = {
  longDuration: (h: number, min: number) => (h > 0 ? `${h} h ${min} min` : `${min} min`),
  single: "Single",
  ep: "EP",
  album: "Album",
  editorial: "Éditoriale",
  yourPlaylist: "Votre playlist",
  playlist: "Playlist",
  artist: "Artiste",
  mix: "Mix",
  percent: (n: number) => `${num(n)} %`,
  muted: "coupé",

  verdict: {
    mutedLabel: "Son coupé",
    mutedDetail: "son coupé dans mpv",
    gainLabel: "Volume logiciel",
    gainDetail: (level: number) =>
      `volume ${level} % : gain appliqué par mpv, plus bit-perfect (100 % pour le rétablir)`,
    withVolume: (detail: string, volume: string) => `${detail} ; volume ${volume}`,
    normalizedLabel: "Volume normalisé",
    normalizedDetail: (gain: string, engine: string) =>
      `ReplayGain ${gain} appliqué par ${engine}, plus bit-perfect`,
    withNormalization: (detail: string, gain: string) => `${detail} ; ReplayGain ${gain}`,
    equalizerLabel: "Égaliseur",
    equalizerDetail: (name: string, engine: string) =>
      `profil « ${name} » appliqué par ${engine}, plus bit-perfect`,
    withEqualizer: (detail: string, name: string) => `${detail} ; égaliseur « ${name} »`,
    noStream: "Aucun flux",
    lossyLabel: "Compressé",
    lossyDetail: "flux AAC avec perte",
    waitingLabel: "En attente",
    waitingDetail: "sortie audio pas encore ouverte",
    resampledLabel: "Rééchantillonné",
    reducedLabel: "Profondeur réduite",
    nativeLabel: "Fréquence native",
    nativeDetail: "mpv transmet sans conversion ; en mode partagé, le système peut encore mixer",
    nativeDetailAndroid:
      "Media3 transmet sans conversion ; Android peut encore mixer ou réencoder (Bluetooth)",
    bitPerfectLabel: "Bit-perfect",
    bitPerfectDetail: "mpv transmet sans conversion, en mode exclusif sur le périphérique",
    bitPerfectDetailAndroid: "Media3 transmet sans conversion, en mode bit-perfect sur le DAC USB",
    deviceRefused: (from: string, to: string) =>
      `${from} → ${to} kHz : fréquence refusée par le périphérique en exclusif`,
  },

  /** Note names, from C to B (Do to Si in French). */
  notes: { C: "Do", D: "Ré", E: "Mi", F: "Fa", G: "Sol", A: "La", B: "Si" } as Record<
    string,
    string
  >,
  major: " majeur",
  minor: " mineur",
  bits: (n: number) => `${n} bits`,
  float32: "32 bits flottant",
  /** Android offload (gitea#474): the compressed stream is decoded by the phone's audio chip. */
  offload: "décodé par la puce audio",
};

export const en: typeof fr = {
  longDuration: (h: number, min: number) => (h > 0 ? `${h} h ${min} min` : `${min} min`),
  single: "Single",
  ep: "EP",
  album: "Album",
  editorial: "Editorial",
  yourPlaylist: "Your playlist",
  playlist: "Playlist",
  artist: "Artist",
  mix: "Mix",
  percent: (n: number) => `${num(n)}%`,
  muted: "muted",

  verdict: {
    mutedLabel: "Muted",
    mutedDetail: "muted in mpv",
    gainLabel: "Software volume",
    gainDetail: (level: number) =>
      `volume ${level}%: gain applied by mpv, no longer bit-perfect (set 100% to restore)`,
    withVolume: (detail: string, volume: string) => `${detail}; volume ${volume}`,
    normalizedLabel: "Normalized volume",
    normalizedDetail: (gain: string, engine: string) =>
      `ReplayGain ${gain} applied by ${engine}, no longer bit-perfect`,
    withNormalization: (detail: string, gain: string) => `${detail}; ReplayGain ${gain}`,
    equalizerLabel: "Equalizer",
    equalizerDetail: (name: string, engine: string) =>
      `“${name}” profile applied by ${engine}, no longer bit-perfect`,
    withEqualizer: (detail: string, name: string) => `${detail}; “${name}” equalizer`,
    noStream: "No stream",
    lossyLabel: "Compressed",
    lossyDetail: "lossy AAC stream",
    waitingLabel: "Waiting",
    waitingDetail: "audio output not open yet",
    resampledLabel: "Resampled",
    reducedLabel: "Reduced bit depth",
    nativeLabel: "Native rate",
    nativeDetail: "mpv passes it through unchanged; in shared mode, the system may still mix",
    nativeDetailAndroid:
      "Media3 passes it through unchanged; Android may still mix or re-encode (Bluetooth)",
    bitPerfectLabel: "Bit-perfect",
    bitPerfectDetail: "mpv passes it through unchanged, in exclusive mode on the device",
    bitPerfectDetailAndroid: "Media3 passes it through unchanged, bit-perfect on the USB DAC",
    deviceRefused: (from: string, to: string) =>
      `${from} → ${to} kHz: rate refused by the device in exclusive mode`,
  },

  notes: { C: "C", D: "D", E: "E", F: "F", G: "G", A: "A", B: "B" },
  major: " major",
  minor: " minor",
  bits: (n: number) => `${n}-bit`,
  float32: "32-bit float",
  offload: "decoded by the audio chip",
};
