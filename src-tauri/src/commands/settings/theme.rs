//! The themes, by identifier: what `data-theme` and the stylesheets of `src/themes/` are named after.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum Theme {
    /// Frosted glass over the cover, colors tuned to the album.
    #[default]
    Seaglass,
    /// Light version of Seaglass, white frosted glass (#513).
    #[serde(rename = "seaglass-light")]
    SeaglassLight,
    /// Dark and dense console, signal path up front.
    Studio,
    /// Light version of Studio, paper white console (#513).
    #[serde(rename = "studio-light")]
    StudioLight,
    /// Light, editorial, large typography.
    Atelier,
    /// Dark version of Atelier, warm black paper (#513).
    #[serde(rename = "atelier-dark")]
    AtelierDark,
    /// Acid neons, liquid chrome and holograms on black.
    Acidwave,
    /// Dreamy vector landscape, flat pastels and floating objects.
    Surreal,
    /// Dark version of Surrealism, the landscape by moonlight (#513).
    #[serde(rename = "surreal-dark")]
    SurrealDark,
    /// Hopeful, green future: light, deep greens, solar gold (gitea#65).
    Solarpunk,
    /// Dark version of Solarpunk, the garden at night (#513).
    #[serde(rename = "solarpunk-dark")]
    SolarpunkDark,
    /// Neon city and targeting interface: yellow, cyan, magenta, cut corners (gitea#66).
    Cyberpunk,
    /// Soft tone-on-tone reliefs, light: raised controls, flat lists (gitea#67).
    Neumorph,
    /// Dark version of Neumorphism, graphite (gitea#67).
    #[serde(rename = "neumorph-dark")]
    NeumorphDark,
    /// Monochrome CRT screen, all monospace; the accent is the phosphor color (gitea#68).
    Terminal,
    /// Light version of Terminal, its printout on listing paper (#513).
    #[serde(rename = "terminal-light")]
    TerminalLight,
    /// Risograph-printed zine: paper, two inks, halftone, misregistration (gitea#69).
    Riso,
    /// Dark version of Risograph, fluorescent inks on black paper (#513).
    #[serde(rename = "riso-dark")]
    RisoDark,
    /// Bauhaus poster: grid, primaries, geometric shapes (gitea#70).
    Bauhaus,
    /// Dark version of Bauhaus, black paper (#513).
    #[serde(rename = "bauhaus-dark")]
    BauhausDark,
    /// Aircraft livery spec sheet: glacier blue, slate, signal yellow (gitea#101).
    Aero,
    /// Dark version of Aero, pale ink on slate (#513).
    #[serde(rename = "aero-dark")]
    AeroDark,
    /// Neo-retro bodywork in satin aluminum, amber pixel lights, light (gitea#175).
    Alloy,
    /// Dark version of Alloy, gunmetal (gitea#175).
    #[serde(rename = "alloy-dark")]
    AlloyDark,
    /// OLED black: pure black background, thin rules, no blur or decor; only the cover in
    /// color (gitea#338).
    Midnight,
    /// Japanese print: washi paper, indigo ink, vermilion seal, flat waves (gitea#338).
    Estampe,
    /// Dark version of Estampe, a night scene under the moon (#513).
    #[serde(rename = "estampe-dark")]
    EstampeDark,
    /// Art deco: midnight blue, gold rules, corner fans, cartouches with cut corners (gitea#338).
    Artdeco,
    /// Light version of Art deco, navy ink and gold on ivory paper (#513).
    #[serde(rename = "artdeco-light")]
    ArtdecoLight,
    /// 70s-80s hi-fi: walnut, burnt orange, amplifier faces, reels and VU meters (gitea#338).
    Cassette,
    /// Light version of Cassette, blond wood and cream front panels (#513).
    #[serde(rename = "cassette-light")]
    CassetteLight,
    /// The movie theater: theater black, red velvet, ivory title cards (gitea#339).
    Seance,
    /// Spaceship screens of 70s-80s sci-fi: amber, numbered blocks, indicator lights (gitea#339).
    Onboard,
    /// Light version of Ship Computer, ivory plastic (#513).
    #[serde(rename = "onboard-light")]
    OnboardLight,
    /// Film noir: strict black and white, venetian blinds, typewriter (gitea#339).
    Noir,
    /// Grand hotel: pastel, symmetrical comedy, dusty pink and burgundy, cartouches (gitea#339).
    Hotel,
    /// Dark version of Grand hotel, burgundy walls (#513).
    #[serde(rename = "hotel-dark")]
    HotelDark,
    /// Desert: sand, ochres, low horizon, a rare deep blue accent (gitea#339).
    Desert,
    /// Dark version of Desert, moonlit dunes (#513).
    #[serde(rename = "desert-dark")]
    DesertDark,
    /// Cut-paper title sequence of the 50s-60s: black paper, orange and red cutouts (gitea#339).
    Generique,
}
