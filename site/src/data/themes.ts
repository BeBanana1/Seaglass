// Catalog of all 23 theme families (40 variants) for the website gallery, mirroring
// `src/lib/themes.ts` and `src/lib/i18n/settings/themes.ts`.

export interface ThemeVariant {
  id: string;
  scheme: "light" | "dark";
}

export interface ThemeEntry {
  family: string;
  variants: ThemeVariant[];
  en: { name: string; description: string };
  fr: { name: string; description: string };
}

export const THEMES: ThemeEntry[] = [
  {
    family: "seaglass",
    variants: [
      { id: "seaglass-light", scheme: "light" },
      { id: "seaglass", scheme: "dark" },
    ],
    en: {
      name: "Seaglass",
      description: "Frosted glass over the current cover; colors follow the album.",
    },
    fr: {
      name: "Verre de mer",
      description: "Verre dépoli sur la pochette en cours ; les couleurs suivent l'album.",
    },
  },
  {
    family: "studio",
    variants: [
      { id: "studio-light", scheme: "light" },
      { id: "studio", scheme: "dark" },
    ],
    en: {
      name: "Studio",
      description: "Dark, dense console with the signal path up front.",
    },
    fr: {
      name: "Studio",
      description: "Console sombre et dense, la chaîne audio au premier plan.",
    },
  },
  {
    family: "atelier",
    variants: [
      { id: "atelier", scheme: "light" },
      { id: "atelier-dark", scheme: "dark" },
    ],
    en: {
      name: "Atelier",
      description: "Light and editorial, large type, plenty of air.",
    },
    fr: {
      name: "Atelier",
      description: "Clair et éditorial, grande typographie, beaucoup d'air.",
    },
  },
  {
    family: "acidwave",
    variants: [{ id: "acidwave", scheme: "dark" }],
    en: {
      name: "Acidwave",
      description: "Acid neons, liquid chrome and holograms; it pulses while playing.",
    },
    fr: {
      name: "Acidwave",
      description: "Néons acides, chrome liquide et hologrammes ; ça pulse pendant la lecture.",
    },
  },
  {
    family: "surreal",
    variants: [
      { id: "surreal", scheme: "light" },
      { id: "surreal-dark", scheme: "dark" },
    ],
    en: {
      name: "Surrealism",
      description: "Dreamlike vector landscape tinted by the album, with floating objects.",
    },
    fr: {
      name: "Surréalisme",
      description: "Paysage vectoriel onirique teinté par l'album, objets qui flottent.",
    },
  },
  {
    family: "solarpunk",
    variants: [
      { id: "solarpunk", scheme: "light" },
      { id: "solarpunk-dark", scheme: "dark" },
    ],
    en: {
      name: "Solarpunk",
      description: "A green, sunlit future: foliage, solar gold, Art Nouveau curves.",
    },
    fr: {
      name: "Solarpunk",
      description: "Futur végétal et lumineux : feuillages, or solaire, formes Art nouveau.",
    },
  },
  {
    family: "cyberpunk",
    variants: [{ id: "cyberpunk", scheme: "dark" }],
    en: {
      name: "Cyberpunk",
      description: "A HUD in a neon city: signal yellow, cyan, cut corners.",
    },
    fr: {
      name: "Cyberpunk",
      description: "Interface de visée dans une ville néon : jaune signal, cyan, angles coupés.",
    },
  },
  {
    family: "neumorph",
    variants: [
      { id: "neumorph", scheme: "light" },
      { id: "neumorph-dark", scheme: "dark" },
    ],
    en: {
      name: "Neumorphism",
      description: "Soft, tone-on-tone relief: raised controls, inset grooves, flat lists.",
    },
    fr: {
      name: "Neumorphism",
      description:
        "Reliefs doux ton sur ton : commandes en relief, rainures en creux, listes à plat.",
    },
  },
  {
    family: "terminal",
    variants: [
      { id: "terminal-light", scheme: "light" },
      { id: "terminal", scheme: "dark" },
    ],
    en: {
      name: "Terminal",
      description: "Monochrome CRT, all monospace; the accent color becomes the phosphor.",
    },
    fr: {
      name: "Terminal",
      description:
        "Écran cathodique monochrome, tout en mono ; la couleur d'accent devient celle du phosphore.",
    },
  },
  {
    family: "riso",
    variants: [
      { id: "riso", scheme: "light" },
      { id: "riso-dark", scheme: "dark" },
    ],
    en: {
      name: "Risograph",
      description: "A two-ink printed zine: grainy paper, halftone, slight misregistration.",
    },
    fr: {
      name: "Risographie",
      description:
        "Fanzine imprimé en deux encres : papier grainé, trame, léger décalage de repérage.",
    },
  },
  {
    family: "bauhaus",
    variants: [
      { id: "bauhaus", scheme: "light" },
      { id: "bauhaus-dark", scheme: "dark" },
    ],
    en: {
      name: "Bauhaus",
      description: "A geometric poster: strict grid, red, yellow, blue, circles and squares.",
    },
    fr: {
      name: "Bauhaus",
      description: "Affiche géométrique : grille stricte, rouge, jaune, bleu, cercles et carrés.",
    },
  },
  {
    family: "aero",
    variants: [
      { id: "aero", scheme: "light" },
      { id: "aero-dark", scheme: "dark" },
    ],
    en: {
      name: "Aero",
      description:
        "An aircraft livery spec sheet: ice blue, slate ink, signal yellow, registration marks.",
    },
    fr: {
      name: "Aéro",
      description:
        "Fiche technique de livrée d'avion : bleu glacier, encre ardoise, jaune signal, repères.",
    },
  },
  {
    family: "alloy",
    variants: [
      { id: "alloy", scheme: "light" },
      { id: "alloy-dark", scheme: "dark" },
    ],
    en: {
      name: "Alloy",
      description: "Neo-retro bodywork: satin aluminium, folded lines, amber pixel lights.",
    },
    fr: {
      name: "Alliage",
      description:
        "Carrosserie néo-rétro : aluminium satiné, lignes cassées, feux en pixels ambre.",
    },
  },
  {
    family: "midnight",
    variants: [{ id: "midnight", scheme: "dark" }],
    en: {
      name: "Midnight",
      description:
        "Pure black, hairlines, no decoration: the cover art is the only color. Easy on OLED screens.",
    },
    fr: {
      name: "Minuit",
      description:
        "Noir pur, filets fins, aucun décor : la pochette est la seule couleur. Économe sur les écrans OLED.",
    },
  },
  {
    family: "estampe",
    variants: [
      { id: "estampe", scheme: "light" },
      { id: "estampe-dark", scheme: "dark" },
    ],
    en: {
      name: "Estampe",
      description:
        "A Japanese woodblock print on washi paper: indigo ink, flat waves, a vermilion seal.",
    },
    fr: {
      name: "Estampe",
      description:
        "Gravure japonaise sur papier washi : encre indigo, vagues en aplats, cachet vermillon.",
    },
  },
  {
    family: "artdeco",
    variants: [
      { id: "artdeco-light", scheme: "light" },
      { id: "artdeco", scheme: "dark" },
    ],
    en: {
      name: "Art Deco",
      description: "A 1920s poster: midnight blue, gold rules, fans, geometric capitals.",
    },
    fr: {
      name: "Art déco",
      description:
        "Affiche des années 1920 : bleu nuit, filets dorés, éventails, capitales géométriques.",
    },
  },
  {
    family: "cassette",
    variants: [
      { id: "cassette-light", scheme: "light" },
      { id: "cassette", scheme: "dark" },
    ],
    en: {
      name: "Cassette",
      description:
        "A 1970s hi-fi system: walnut, burnt orange, amplifier faceplates, tape reels and VU meters.",
    },
    fr: {
      name: "Cassette",
      description:
        "Chaîne hi-fi des années 70 : noyer, orange brûlé, façades d'ampli, bobines et vumètres.",
    },
  },
  {
    family: "seance",
    variants: [{ id: "seance", scheme: "dark" }],
    en: {
      name: "Showing",
      description:
        "The movie theater: dark auditorium, red velvet, ivory title cards, widescreen Now Playing.",
    },
    fr: {
      name: "Séance",
      description:
        "La salle de cinéma : noir de salle, velours rouge, cartons-titres ivoire, « En lecture » en format large.",
    },
  },
  {
    family: "onboard",
    variants: [
      { id: "onboard-light", scheme: "light" },
      { id: "onboard", scheme: "dark" },
    ],
    en: {
      name: "Ship Computer",
      description:
        "Starship screens from 1970s-80s science fiction: amber, numbered blocks, indicator lights and dials.",
    },
    fr: {
      name: "Ordinateur de bord",
      description:
        "Écrans de vaisseau de la science-fiction des années 70-80 : ambre, blocs numérotés, voyants et cadrans.",
    },
  },
  {
    family: "noir",
    variants: [{ id: "noir", scheme: "dark" }],
    en: {
      name: "Film Noir",
      description:
        "Strict black and white, venetian blind shadows, typewriter type; only the covers keep their color.",
    },
    fr: {
      name: "Film noir",
      description:
        "Noir et blanc strict, ombres de stores vénitiens, machine à écrire ; seules les pochettes restent en couleur.",
    },
  },
  {
    family: "hotel",
    variants: [
      { id: "hotel", scheme: "light" },
      { id: "hotel-dark", scheme: "dark" },
    ],
    en: {
      name: "Grand Hotel",
      description:
        "A pastel, symmetrical comedy: powder pink, burgundy and mustard, double frames, cartouches and medallions.",
    },
    fr: {
      name: "Grand hôtel",
      description:
        "Comédie pastel et symétrique : rose poudré, bordeaux et moutarde, cadres doubles, cartouches et médaillons.",
    },
  },
  {
    family: "desert",
    variants: [
      { id: "desert", scheme: "light" },
      { id: "desert-dark", scheme: "dark" },
    ],
    en: {
      name: "Desert",
      description:
        "A space opera of sand: ochres, dunes and pale sky, a low horizon, thin and widely spaced type.",
    },
    fr: {
      name: "Désert",
      description:
        "Space opera des sables : ocres, sable et ciel pâle, horizon bas, typographie fine et très espacée.",
    },
  },
  {
    family: "generique",
    variants: [{ id: "generique", scheme: "dark" }],
    en: {
      name: "Title Sequence",
      description:
        "1950s-60s cut paper: orange, red and cream shapes on black paper, crooked cuts, a jagged line.",
    },
    fr: {
      name: "Générique",
      description:
        "Papier découpé des années 50-60 : aplats orange, rouges et crème sur papier noir, coupes de travers, ligne brisée.",
    },
  },
];
