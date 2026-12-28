//! The settings as the player sees them: one list, from which the launcher and the game's own Esc menu both make their
//! rows, so that neither has a setting the other lacks. (Only what belongs to the launcher itself is not here: the
//! game's folder, the graphics card, its text size.)

use aerugo_gfx::PresentMode;
use aerugo_sim::escmenu::{EscKind, EscPages, EscRow, Words};
use aerugo_vfs::Language;

use crate::settings::{MusicSet, Preset, Settings, VoiceLanguage};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Id {
    WindowSize,
    FullScreen,
    Sync,
    FrameLimit,
    VariableRate,
    KeepWide,
    RenderScale,
    Upscale,
    Brightness,
    Preset,
    TextureQuality,
    TextureEnlarge,
    Anisotropy,
    Shadow,
    Msaa,
    EdgeFilter,
    Occlusion,
    ContactShadows,
    Reflections,
    RayShadows,
    RayColours,
    RayMagic,
    RayMirrors,
    Sharpen,
    Glow,
    MotionBlur,
    SmoothMotion,
    DeepColour,
    Mute,
    Master,
    Music,
    Effects,
    Voices,
    Soundtrack,
    MuteAway,
    Listening,
    Night,
    VoiceLanguage,
    TextLanguage,
    TextSize,
    SkipIntro,
    SkipScenes,
    Vibration,
    SwapConfirm,
    ButtonPictures,
}

/// The launcher's groups. In the game's menu Display and Picture are its video page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Display,
    Picture,
    Sound,
    Game,
}

impl Section {
    pub const ALL: [Section; 4] = [Section::Display, Section::Picture, Section::Sound, Section::Game];

    pub fn label(self) -> &'static str {
        match self {
            Section::Display => "Display",
            Section::Picture => "Picture",
            Section::Sound => "Sound",
            Section::Game => "Game",
        }
    }
}

use Id::*;

const DISPLAY: [Id; 9] =
    [WindowSize, FullScreen, Sync, FrameLimit, VariableRate, KeepWide, RenderScale, Upscale, Brightness];
const PICTURE: [Id; 19] = [
    Id::Preset,
    TextureQuality,
    TextureEnlarge,
    Anisotropy,
    Shadow,
    Msaa,
    EdgeFilter,
    Occlusion,
    ContactShadows,
    Reflections,
    RayShadows,
    RayColours,
    RayMagic,
    RayMirrors,
    Sharpen,
    Glow,
    MotionBlur,
    SmoothMotion,
    DeepColour,
];
const SOUND: [Id; 9] = [Mute, Master, Music, Effects, Voices, Soundtrack, Id::Listening, Night, MuteAway];
const GAME: [Id; 8] = [
    Id::VoiceLanguage,
    TextLanguage,
    TextSize,
    SkipIntro,
    Id::SkipScenes,
    Vibration,
    SwapConfirm,
    Id::ButtonPictures,
];

impl Section {
    pub fn ids(self) -> &'static [Id] {
        match self {
            Section::Display => &DISPLAY,
            Section::Picture => &PICTURE,
            Section::Sound => &SOUND,
            Section::Game => &GAME,
        }
    }
}

/// A text: the English one (the launcher's), and what the game's menu says — the remaster's own line where it has one, else
/// ours in French, Spanish, German and Italian (English in the other languages).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub english: String,
    game: InGame,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum InGame {
    Line(u16),
    Ours([&'static str; 4]),
    Same,
}

fn line(english: &str, line: u16) -> Text {
    Text { english: english.to_owned(), game: InGame::Line(line) }
}

fn ours(english: &str, others: [&'static str; 4]) -> Text {
    Text { english: english.to_owned(), game: InGame::Ours(others) }
}

/// Numbers and names, the same everywhere.
fn same(text: impl Into<String>) -> Text {
    Text { english: text.into(), game: InGame::Same }
}

impl Text {
    fn words(&self, lang: Language) -> Words {
        match &self.game {
            InGame::Line(n) => Words::Line(*n),
            InGame::Same => Words::Own(self.english.clone()),
            InGame::Ours([fr, es, de, it]) => Words::Own(
                match lang {
                    Language::French => fr,
                    Language::Spanish => es,
                    Language::German => de,
                    Language::Italian => it,
                    _ => self.english.as_str(),
                }
                .to_owned(),
            ),
        }
    }
}

/// A language by its own name, where every font has the letters.
fn own_name(l: Language) -> &'static str {
    match l {
        Language::French => "Français",
        Language::Spanish => "Español",
        Language::German => "Deutsch",
        Language::Italian => "Italiano",
        other => other.name(),
    }
}

/// How an option is changed; a value is the place among the choices, or the bar's number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Switch,
    Choice(Vec<Text>),
    /// 0 to 100.
    Bar,
}

/// What this computer can do, as far as the options go by it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// The display's full screen sizes.
    pub sizes: Vec<(u32, u32)>,
    pub sync: Vec<PresentMode>,
    /// The graphics card can trace rays.
    pub rays: bool,
}

const FRAME_LIMITS: [u32; 9] = [0, 30, 60, 90, 120, 144, 165, 240, 360];
const RENDER_SCALES: [u32; 7] = [50, 75, 100, 125, 150, 175, 200];
const TEXT_SIZES: [u32; 4] = [100, 115, 130, 150];
const ANISOTROPY: [u32; 5] = [0, 2, 4, 8, 16];
const MSAA: [u32; 4] = [1, 2, 4, 8];
/// The settings' numbers from low to high.
const SHADOW: [u32; 4] = [0, 3, 2, 1];
const TEXTURE_QUALITY: [u32; 3] = [2, 1, 0];
const LANGUAGES: [Language; 9] = Language::ALL;

/// The steps offered with the value in use among them, in order.
fn with_own(steps: &[u32], own: u32) -> Vec<u32> {
    let mut all: Vec<u32> = steps.iter().copied().chain([own]).collect();
    all.sort_unstable();
    all.dedup();
    all
}

fn sizes(s: &Settings, facts: &Facts) -> Vec<(u32, u32)> {
    let own = (s.window.width, s.window.height);
    let mut all: Vec<_> = facts.sizes.iter().copied().chain([own]).collect();
    all.sort_unstable();
    all.dedup();
    all
}

fn syncs(facts: &Facts) -> Vec<PresentMode> {
    let order = [PresentMode::Immediate, PresentMode::Mailbox, PresentMode::FifoRelaxed, PresentMode::Fifo];
    order.into_iter().filter(|m| *m == PresentMode::Fifo || facts.sync.contains(m)).collect()
}

/// The place of the value among the steps, or of the nearest one below it.
fn place(steps: &[u32], v: u32) -> i32 {
    let below = steps.iter().enumerate().filter(|(_, s)| **s <= v).max_by_key(|(_, s)| **s);
    below.map_or(0, |(i, _)| i as i32)
}

fn exact(steps: &[u32], v: u32) -> i32 {
    steps.iter().position(|&s| s == v).unwrap_or(0) as i32
}

impl Id {
    pub const fn number(self) -> u16 {
        self as u16
    }

    pub fn from_number(n: u16) -> Option<Id> {
        Section::ALL.iter().flat_map(|s| s.ids()).copied().find(|id| id.number() == n)
    }

    pub fn label(self) -> Text {
        match self {
            WindowSize => line("Window size", 0x231),
            FullScreen => line("Screen mode", 0x233),
            Sync => line("Vertical sync", 0x23a),
            FrameLimit => ours(
                "Frame rate limit",
                ["Limite d'images/s", "Límite de fotogramas", "Bildratenlimit", "Limite di fotogrammi"],
            ),
            VariableRate => same("FreeSync / G-Sync"),
            KeepWide => ours(
                "Keep the picture 16:9",
                [
                    "Garder l'image en 16:9",
                    "Mantener la imagen en 16:9",
                    "Bild in 16:9 lassen",
                    "Mantieni immagine 16:9",
                ],
            ),
            RenderScale => {
                ours("3D resolution", ["Résolution 3D", "Resolución 3D", "3D-Auflösung", "Risoluzione 3D"])
            }
            Upscale => ours(
                "Sharp upscaling",
                ["Agrandissement net", "Ampliación nítida", "Scharfes Hochskalieren", "Ingrandimento nitido"],
            ),
            Brightness => line("Brightness", 0x238),
            Id::Preset => ours(
                "Quality preset",
                ["Qualité prédéfinie", "Calidad predefinida", "Qualitätsvorgabe", "Qualità predefinita"],
            ),
            TextureQuality => line("Texture quality", 0x249),
            TextureEnlarge => ours(
                "Texture enlargement",
                [
                    "Agrandissement des textures",
                    "Ampliación de texturas",
                    "Texturvergrößerung",
                    "Ingrandimento texture",
                ],
            ),
            Anisotropy => line("Texture filtering", 0x23e),
            Shadow => line("Shadows", 0x244),
            Msaa => line("Anti-aliasing (MSAA)", 0x24e),
            EdgeFilter => line("Edge smoothing (post filter)", 0x258),
            Occlusion => line("Ambient occlusion", 0x264),
            ContactShadows => ours(
                "Contact shadows",
                ["Ombres de contact", "Sombras de contacto", "Kontaktschatten", "Ombre di contatto"],
            ),
            Reflections => ours(
                "Water reflections",
                ["Reflets dans l'eau", "Reflejos en el agua", "Wasserspiegelungen", "Riflessi nell'acqua"],
            ),
            RayShadows => ours(
                "Ray traced shadows",
                [
                    "Ombres par lancer de rayons",
                    "Sombras con trazado de rayos",
                    "Schatten mit Raytracing",
                    "Ombre in ray tracing",
                ],
            ),
            RayColours => ours(
                "Ray traced surroundings",
                [
                    "Environnement par rayons",
                    "Entorno con trazado de rayos",
                    "Umgebung mit Raytracing",
                    "Ambiente in ray tracing",
                ],
            ),
            RayMagic => ours(
                "Ray traced magic light",
                [
                    "Lumière magique par rayons",
                    "Luz mágica con trazado de rayos",
                    "Magielicht mit Raytracing",
                    "Luce magica in ray tracing",
                ],
            ),
            RayMirrors => ours(
                "Ray traced reflections",
                [
                    "Reflets par lancer de rayons",
                    "Reflejos con trazado de rayos",
                    "Spiegelungen mit Raytracing",
                    "Riflessi in ray tracing",
                ],
            ),
            Sharpen => line("Sharpen (unsharp mask)", 0x260),
            Glow => ours("Glow", ["Halo lumineux", "Resplandor", "Leuchteffekt", "Bagliore"]),
            MotionBlur => ours(
                "Motion blur",
                [
                    "Flou de mouvement",
                    "Desenfoque de movimiento",
                    "Bewegungsunschärfe",
                    "Sfocatura movimento",
                ],
            ),
            SmoothMotion => ours(
                "Smooth motion",
                ["Mouvements fluides", "Movimiento fluido", "Flüssige Bewegungen", "Movimenti fluidi"],
            ),
            DeepColour => ours(
                "10-bit colour",
                ["Couleurs 10 bits", "Color de 10 bits", "10-Bit-Farben", "Colori a 10 bit"],
            ),
            Mute => ours("Mute", ["Muet", "Silencio", "Stumm", "Muto"]),
            Master => line("Master volume", 0x22f),
            Music => line("Music", 0x22b),
            Effects => line("Sound effects", 0x22d),
            Voices => line("Voices", 0x229),
            Soundtrack => ours("Soundtrack", ["Bande-son", "Banda sonora", "Soundtrack", "Colonna sonora"]),
            MuteAway => ours(
                "Mute in the background",
                [
                    "Muet en arrière-plan",
                    "Silencio en segundo plano",
                    "Im Hintergrund stumm",
                    "Muto in background",
                ],
            ),
            Id::Listening => ours("Heard with", ["Écoute", "Escucha", "Wiedergabe", "Ascolto"]),
            Night => ours("Night mode", ["Mode nuit", "Modo nocturno", "Nachtmodus", "Modalità notte"]),
            Id::VoiceLanguage => ours(
                "Voices and movies",
                ["Voix et cinématiques", "Voces y vídeos", "Stimmen und Filme", "Voci e filmati"],
            ),
            TextLanguage => ours(
                "Text language",
                ["Langue des textes", "Idioma del texto", "Textsprache", "Lingua dei testi"],
            ),
            TextSize => ours(
                "Message text size",
                [
                    "Taille des messages",
                    "Tamaño de los mensajes",
                    "Größe der Nachrichten",
                    "Grandezza dei messaggi",
                ],
            ),
            Id::ButtonPictures => ours(
                "Button pictures",
                ["Images des boutons", "Imágenes de los botones", "Tastensymbole", "Immagini dei pulsanti"],
            ),
            SkipIntro => ours(
                "Skip logos and intro",
                [
                    "Passer logos et intro",
                    "Omitir logos e intro",
                    "Logos und Intro auslassen",
                    "Salta loghi e intro",
                ],
            ),
            Id::SkipScenes => ours(
                "Skip cutscenes",
                ["Passer les scènes", "Saltar escenas", "Szenen überspringen", "Salta le scene"],
            ),
            Vibration => ours("Vibration", ["Vibrations", "Vibración", "Vibration", "Vibrazione"]),
            SwapConfirm => ours(
                "Confirm with the right button",
                [
                    "Valider avec le bouton droit",
                    "Confirmar con el botón derecho",
                    "Bestätigen mit rechter Taste",
                    "Conferma col tasto destro",
                ],
            ),
        }
    }

    pub fn help(self) -> Text {
        match self {
            WindowSize => line("The size of the game's window. Full screen takes the whole display.", 0x232),
            FullScreen => line("The game over the whole display (F11 switches at any time).", 0x234),
            Sync => line("On never tears. Mailbox does not either and answers faster. Off may tear.", 0x23b),
            FrameLimit => ours(
                "The most pictures drawn in a second. The game itself always runs at its own speed.",
                [
                    "Nombre maximal d'images par seconde. La vitesse du jeu ne change pas.",
                    "Máximo de imágenes por segundo. La velocidad del juego no cambia.",
                    "Höchstzahl der Bilder pro Sekunde. Die Spielgeschwindigkeit bleibt gleich.",
                    "Numero massimo di immagini al secondo. La velocità del gioco non cambia.",
                ],
            ),
            VariableRate => ours(
                "For displays that wait for the game: draws just below their rate. Use it with vertical sync on.",
                [
                    "Pour les écrans qui attendent le jeu : juste sous leur fréquence. Avec la synchro verticale.",
                    "Para pantallas que esperan al juego: justo por debajo de su frecuencia. Con sincronización vertical.",
                    "Für Bildschirme, die auf das Spiel warten: knapp unter ihrer Bildrate. Mit vertikaler Synchronisation.",
                    "Per schermi che attendono il gioco: appena sotto la loro frequenza. Con il sincronismo verticale.",
                ],
            ),
            KeepWide => ours(
                "Black bars on displays of another shape, instead of more of the scene at the sides.",
                [
                    "Bandes noires sur les écrans d'un autre format, au lieu d'une vue élargie.",
                    "Barras negras en pantallas de otro formato, en lugar de una vista más amplia.",
                    "Schwarze Balken auf Bildschirmen anderer Form statt eines breiteren Blickfelds.",
                    "Bande nere sugli schermi di altro formato, invece di una vista più ampia.",
                ],
            ),
            RenderScale => ours(
                "The 3D picture's size against the window's. Automatic keeps 60 pictures a second.",
                [
                    "Taille de l'image 3D par rapport à la fenêtre. Automatique garde 60 images par seconde.",
                    "Tamaño de la imagen 3D respecto a la ventana. Automática mantiene 60 imágenes por segundo.",
                    "Größe des 3D-Bildes im Verhältnis zum Fenster. Automatisch hält 60 Bilder pro Sekunde.",
                    "Dimensione dell'immagine 3D rispetto alla finestra. Automatica mantiene 60 immagini al secondo.",
                ],
            ),
            Upscale => ours(
                "Keeps edges sharp while the 3D resolution is below 100%.",
                [
                    "Garde les contours nets quand la résolution 3D est sous 100 %.",
                    "Mantiene nítidos los bordes con una resolución 3D menor del 100 %.",
                    "Hält Kanten scharf, solange die 3D-Auflösung unter 100 % liegt.",
                    "Mantiene nitidi i contorni con una risoluzione 3D sotto il 100%.",
                ],
            ),
            Brightness => line("50 is the game's own.", 0x239),
            Id::Preset => ours(
                "Sets the eight settings below. High is the remaster's own highest.",
                [
                    "Règle les huit options suivantes. Élevée est le maximum du remaster.",
                    "Ajusta las ocho opciones siguientes. Alta es el máximo del remaster.",
                    "Stellt die acht folgenden Punkte ein. Hoch ist das Maximum des Remasters.",
                    "Regola le otto opzioni seguenti. Alta è il massimo del remaster.",
                ],
            ),
            TextureQuality => line("Lower takes less video memory.", 0x24a),
            TextureEnlarge => ours(
                "Smoother edges in textures seen up close. 4x needs more video memory.",
                [
                    "Contours plus lisses des textures vues de près. 4x demande plus de mémoire vidéo.",
                    "Bordes más suaves en texturas vistas de cerca. 4x necesita más memoria de vídeo.",
                    "Glattere Kanten bei nahen Texturen. 4x braucht mehr Grafikspeicher.",
                    "Bordi più morbidi nelle texture viste da vicino. 4x richiede più memoria video.",
                ],
            ),
            Anisotropy => {
                line("Sharper ground and walls at a slant. The remaster's \"16x\" is 4x here.", 0x23f)
            }
            Shadow => line("The shadows' fineness.", 0x245),
            Msaa => line("Smooth edges. Ambient occlusion needs it.", 0x24f),
            EdgeFilter => line("Smooths the edges left in the finished picture.", 0x259),
            Occlusion => ours(
                "Soft shade in corners and folds. Full is Aerugo's own; the others are the game's and need MSAA.",
                [
                    "Ombre douce dans les coins. Complète est d'Aerugo ; les autres, du jeu, demandent le MSAA.",
                    "Sombra suave en rincones. Completa es de Aerugo; las otras, del juego, necesitan MSAA.",
                    "Weiche Schatten in Ecken. Voll ist von Aerugo; die anderen sind die des Spiels und brauchen MSAA.",
                    "Ombra morbida negli angoli. Completa è di Aerugo; le altre, del gioco, richiedono l'MSAA.",
                ],
            ),
            ContactShadows => ours(
                "Characters throw a fine shadow on themselves and on what they stand on.",
                [
                    "Les personnages portent une ombre fine sur eux-mêmes et sur le sol.",
                    "Los personajes proyectan una sombra fina sobre sí mismos y el suelo.",
                    "Figuren werfen einen feinen Schatten auf sich selbst und auf den Boden.",
                    "I personaggi proiettano un'ombra sottile su di sé e sul terreno.",
                ],
            ),
            Reflections => ours(
                "Lakes and rivers mirror what stands at them, as far as it is on the screen.",
                [
                    "Lacs et rivières reflètent ce qui les entoure, tant que c'est à l'écran.",
                    "Lagos y ríos reflejan lo que los rodea, mientras esté en pantalla.",
                    "Seen und Flüsse spiegeln, was an ihnen steht, soweit es im Bild ist.",
                    "Laghi e fiumi riflettono ciò che li circonda, finché è sullo schermo.",
                ],
            ),
            RayShadows => ours(
                "Characters cast their true shadows, in place of ambient occlusion and contact shadows.",
                [
                    "Les vraies ombres des personnages, à la place de l'occlusion et des ombres de contact.",
                    "Las sombras reales de los personajes, en lugar de la oclusión y las sombras de contacto.",
                    "Echte Schatten der Figuren anstelle von Umgebungsverdeckung und Kontaktschatten.",
                    "Le vere ombre dei personaggi, al posto dell'occlusione e delle ombre di contatto.",
                ],
            ),
            RayColours => ours(
                "The painted world tints the characters that stand in it.",
                [
                    "Le décor peint teinte les personnages qui s'y tiennent.",
                    "El mundo pintado tiñe a los personajes que están en él.",
                    "Die gemalte Welt färbt die Figuren, die in ihr stehen.",
                    "Il mondo dipinto colora i personaggi che vi si trovano.",
                ],
            ),
            RayMagic => ours(
                "Spells and other magic light up what is around them.",
                [
                    "Les sorts et autres magies éclairent ce qui les entoure.",
                    "Los hechizos y otras magias iluminan lo que los rodea.",
                    "Zauber und andere Magie beleuchten, was um sie ist.",
                    "Gli incantesimi e altre magie illuminano ciò che li circonda.",
                ],
            ),
            RayMirrors => ours(
                "Water and shiny metal mirror what is really there, also off the screen.",
                [
                    "L'eau et le métal reflètent ce qui est vraiment là, même hors de l'écran.",
                    "El agua y el metal reflejan lo que hay de verdad, también fuera de la pantalla.",
                    "Wasser und blankes Metall spiegeln, was wirklich da ist, auch außerhalb des Bildes.",
                    "L'acqua e il metallo riflettono ciò che c'è davvero, anche fuori dallo schermo.",
                ],
            ),
            Sharpen => line("The remaster's sharpening of the finished picture.", 0x261),
            Glow => ours(
                "Bright places shine over their edges, as the game draws them.",
                [
                    "Les zones claires rayonnent, comme le jeu les dessine.",
                    "Las zonas claras resplandecen, como las dibuja el juego.",
                    "Helle Stellen strahlen über ihre Ränder, wie das Spiel sie zeichnet.",
                    "Le zone chiare risplendono, come le disegna il gioco.",
                ],
            ),
            MotionBlur => ours(
                "The trails the game leaves behind in some scenes.",
                [
                    "Les traînées que le jeu laisse dans certaines scènes.",
                    "Las estelas que el juego deja en algunas escenas.",
                    "Die Spuren, die das Spiel in manchen Szenen zieht.",
                    "Le scie che il gioco lascia in alcune scene.",
                ],
            ),
            SmoothMotion => ours(
                "Pictures between the game's 30 a second.",
                [
                    "Des images entre les 30 du jeu par seconde.",
                    "Imágenes entre las 30 por segundo del juego.",
                    "Bilder zwischen den 30 des Spiels pro Sekunde.",
                    "Immagini tra le 30 al secondo del gioco.",
                ],
            ),
            DeepColour => ours(
                "No bands in fades and skies. From the next start.",
                [
                    "Pas de bandes dans les dégradés. Au prochain démarrage.",
                    "Sin bandas en los degradados. Desde el próximo inicio.",
                    "Keine Streifen in Verläufen. Ab dem nächsten Start.",
                    "Niente bande nelle sfumature. Dal prossimo avvio.",
                ],
            ),
            Mute => ours("No sound at all.", ["Aucun son.", "Sin sonido.", "Kein Ton.", "Nessun suono."]),
            Master => line("All of the sound.", 0x230),
            Music => line("The music's volume.", 0x22c),
            Effects => line("The sound effects' volume.", 0x22e),
            Voices => line("The voices' volume.", 0x22a),
            Soundtrack => ours(
                "The remaster's new recordings, or the PlayStation 2's.",
                [
                    "Les réarrangements du remaster ou la version PlayStation 2.",
                    "Los nuevos arreglos del remaster o la versión de PlayStation 2.",
                    "Die neuen Aufnahmen des Remasters oder die der PlayStation 2.",
                    "I nuovi arrangiamenti del remaster o la versione PlayStation 2.",
                ],
            ),
            MuteAway => ours(
                "No sound while you are in another window.",
                [
                    "Aucun son quand une autre fenêtre est active.",
                    "Sin sonido mientras otra ventana esté activa.",
                    "Kein Ton, solange ein anderes Fenster aktiv ist.",
                    "Nessun suono mentre è attiva un'altra finestra.",
                ],
            ),
            Id::Listening => ours(
                "Headphones bring the two sides together. Surround needs speakers around you.",
                [
                    "Casque : rapproche les deux côtés. Surround : demande des enceintes autour de vous.",
                    "Auriculares: acercan ambos lados. Envolvente: requiere altavoces alrededor.",
                    "Kopfhörer bringen beide Seiten näher. Surround braucht Lautsprecher ringsum.",
                    "Cuffie: avvicinano i due lati. Surround: richiede casse intorno a te.",
                ],
            ),
            Night => ours(
                "Quiet sounds louder, loud ones quieter.",
                [
                    "Les sons faibles plus forts, les sons forts plus faibles.",
                    "Los sonidos bajos más altos y los altos más bajos.",
                    "Leises lauter, Lautes leiser.",
                    "I suoni deboli più forti, quelli forti più deboli.",
                ],
            ),
            Id::VoiceLanguage => ours(
                "The language spoken, whatever the text's is.",
                [
                    "La langue parlée, quelle que soit celle des textes.",
                    "El idioma hablado, sea cual sea el del texto.",
                    "Die gesprochene Sprache, unabhängig von der Textsprache.",
                    "La lingua parlata, qualunque sia quella dei testi.",
                ],
            ),
            TextLanguage => ours(
                "Taken the next time the game is started from the launcher.",
                [
                    "Prise en compte au prochain lancement du jeu.",
                    "Se aplica la próxima vez que se inicie el juego.",
                    "Gilt, wenn das Spiel das nächste Mal gestartet wird.",
                    "Vale dal prossimo avvio del gioco.",
                ],
            ),
            TextSize => ours(
                "The windows and subtitles of the story, as far as there is room.",
                [
                    "Les fenêtres et sous-titres de l'histoire, selon la place.",
                    "Las ventanas y los subtítulos de la historia, según el espacio.",
                    "Fenster und Untertitel der Geschichte, soweit Platz ist.",
                    "Le finestre e i sottotitoli della storia, secondo lo spazio.",
                ],
            ),
            Id::ButtonPictures => ours(
                "Automatic shows those of the keyboard or pad you used last.",
                [
                    "Automatique : ceux du clavier ou de la manette utilisés en dernier.",
                    "Automática: los del teclado o mando usado por última vez.",
                    "Automatisch zeigt die von Tastatur oder Gamepad, was zuletzt benutzt wurde.",
                    "Automatica: quelle della tastiera o del controller usato per ultimo.",
                ],
            ),
            SkipIntro => ours(
                "Starts at New Game / Load Game.",
                [
                    "Commence à Nouvelle partie / Charger.",
                    "Empieza en Nueva partida / Cargar.",
                    "Beginnt bei Neues Spiel / Laden.",
                    "Inizia da Nuova partita / Carica.",
                ],
            ),
            Id::SkipScenes => ours(
                "The story goes on as if you had watched. Choices, battles and small games still wait for you.",
                [
                    "L'histoire continue comme si vous aviez regardé. Choix, combats et mini-jeux vous attendent.",
                    "La historia sigue como si la hubieras visto. Elecciones, combates y minijuegos te esperan.",
                    "Die Geschichte geht weiter wie gesehen. Auswahl, Kämpfe und kleine Spiele warten auf dich.",
                    "La storia prosegue come se l'avessi vista. Scelte, battaglie e minigiochi ti aspettano.",
                ],
            ),
            Vibration => ours(
                "The gamepad's motors.",
                [
                    "Les moteurs de la manette.",
                    "Los motores del mando.",
                    "Die Motoren des Gamepads.",
                    "I motori del controller.",
                ],
            ),
            SwapConfirm => ours(
                "The right face button confirms and the bottom one cancels.",
                [
                    "Le bouton droit valide et le bouton bas annule.",
                    "El botón derecho confirma y el inferior cancela.",
                    "Die rechte Taste bestätigt, die untere bricht ab.",
                    "Il tasto destro conferma e quello in basso annulla.",
                ],
            ),
        }
    }

    pub fn kind(self, s: &Settings, facts: &Facts) -> Kind {
        let low_to_high = |lines: [u16; 3]| {
            let [l, m, h] = lines;
            vec![line("Low", l), line("Medium", m), line("High", h)]
        };
        Kind::Choice(match self {
            VariableRate | KeepWide | ContactShadows | Reflections | RayShadows | RayColours | RayMagic
            | RayMirrors | Upscale | Sharpen | Glow | MotionBlur | SmoothMotion | DeepColour | Mute
            | MuteAway | Night | SkipIntro | Vibration | SwapConfirm => {
                return Kind::Switch;
            }
            Brightness | Master | Music | Effects | Voices => return Kind::Bar,
            Id::Listening => vec![
                ours("Speakers", ["Enceintes", "Altavoces", "Lautsprecher", "Casse"]),
                ours("Headphones", ["Casque", "Auriculares", "Kopfhörer", "Cuffie"]),
                ours("Surround", ["Surround", "Envolvente", "Surround", "Surround"]),
            ],
            TextSize => {
                with_own(&TEXT_SIZES, s.game.text_size).iter().map(|p| same(format!("{p}%"))).collect()
            }
            Id::SkipScenes => vec![
                ours("Never", ["Jamais", "Nunca", "Nie", "Mai"]),
                ours(
                    "By holding cancel",
                    [
                        "En maintenant annuler",
                        "Manteniendo cancelar",
                        "Abbrechen gedrückt halten",
                        "Tenendo premuto annulla",
                    ],
                ),
                ours("Always", ["Toujours", "Siempre", "Immer", "Sempre"]),
            ],
            Id::ButtonPictures => vec![
                ours("Automatic", ["Automatique", "Automática", "Automatisch", "Automatica"]),
                ours("Keyboard", ["Clavier", "Teclado", "Tastatur", "Tastiera"]),
                same("Xbox"),
                same("PlayStation"),
            ],
            WindowSize => sizes(s, facts).iter().map(|(w, h)| same(format!("{w}x{h}"))).collect(),
            FullScreen => vec![line("Window", 0x235), line("Full screen", 0x236)],
            Sync => syncs(facts)
                .into_iter()
                .map(|m| match m {
                    PresentMode::Fifo => line("On", 0x23c),
                    PresentMode::FifoRelaxed => {
                        ours("Adaptive", ["Adaptative", "Adaptativa", "Adaptiv", "Adattiva"])
                    }
                    PresentMode::Mailbox => same("Mailbox"),
                    PresentMode::Immediate => line("Off", 0x23d),
                })
                .collect(),
            FrameLimit => with_own(&FRAME_LIMITS, s.graphics.frame_limit)
                .into_iter()
                .map(|hz| match hz {
                    0 => ours("None", ["Aucune", "Ninguno", "Keines", "Nessuno"]),
                    hz => same(format!("{hz}")),
                })
                .collect(),
            RenderScale => {
                let auto = ours("Automatic", ["Automatique", "Automática", "Automatisch", "Automatica"]);
                let steps = with_own(&RENDER_SCALES, s.graphics.render_scale);
                std::iter::once(auto).chain(steps.iter().map(|p| same(format!("{p}%")))).collect()
            }
            Id::Preset => {
                let mut v = low_to_high([0x24b, 0x24c, 0x24d]);
                v.push(ours("Best", ["Maximale", "Máxima", "Beste", "Massima"]));
                v.push(ours("Custom", ["Personnalisée", "Personalizada", "Eigene", "Personalizzata"]));
                v
            }
            TextureQuality => low_to_high([0x24b, 0x24c, 0x24d]),
            TextureEnlarge => vec![line("Off", 0x243), same("2x"), same("4x")],
            Anisotropy => vec![line("Off", 0x243), same("2x"), same("4x"), same("8x"), same("16x")],
            Shadow => vec![
                line("Off", 0x243),
                line("Low (1024)", 0x246),
                line("Medium (2048)", 0x247),
                line("High (4096)", 0x248),
            ],
            Msaa => vec![line("Off", 0x250), same("2x"), same("4x"), same("8x")],
            EdgeFilter => vec![
                line("Off", 0x25a),
                line("FXAA", 0x25b),
                line("SMAA low", 0x25c),
                line("SMAA medium", 0x25d),
                line("SMAA high", 0x25e),
                line("SMAA ultra", 0x25f),
            ],
            Occlusion => {
                let mut v = vec![line("Off", 0x266)];
                v.extend([line("Low", 0x267), line("Medium", 0x268), line("High", 0x269)]);
                v.push(ours("Full", ["Complète", "Completa", "Voll", "Completa"]));
                v
            }
            Soundtrack => [MusicSet::Arranged, MusicSet::Original].map(|m| same(m.label())).to_vec(),
            Id::VoiceLanguage => {
                [VoiceLanguage::English, VoiceLanguage::Japanese].map(|v| same(v.label())).to_vec()
            }
            TextLanguage => LANGUAGES.iter().map(|&l| same(own_name(l))).collect(),
        })
    }

    pub fn value(self, s: &Settings, facts: &Facts) -> i32 {
        let (a, g) = (&s.audio, &s.graphics);
        match self {
            WindowSize => {
                let own = (s.window.width, s.window.height);
                sizes(s, facts).iter().position(|&m| m == own).unwrap_or(0) as i32
            }
            FullScreen => i32::from(s.window.fullscreen),
            Sync => {
                let own = PresentMode::from_name(&g.present_mode).unwrap_or(PresentMode::Fifo);
                let all = syncs(facts);
                all.iter().position(|&m| m == own).unwrap_or(all.len() - 1) as i32
            }
            FrameLimit => exact(&with_own(&FRAME_LIMITS, g.frame_limit), g.frame_limit),
            VariableRate => i32::from(g.variable_rate),
            KeepWide => i32::from(g.wide_bars),
            RenderScale if g.auto_scale => 0,
            RenderScale => 1 + exact(&with_own(&RENDER_SCALES, g.render_scale), g.render_scale),
            Brightness => g.brightness.min(100) as i32,
            Id::Preset => {
                let now = g.preset();
                crate::settings::Preset::ALL.iter().position(|&p| Some(p) == now).unwrap_or(Preset::ALL.len())
                    as i32
            }
            TextureQuality => exact(&TEXTURE_QUALITY, g.texture_quality),
            TextureEnlarge => g.texture_enlarge.min(2) as i32,
            Anisotropy => place(&ANISOTROPY, g.anisotropy),
            Shadow => exact(&SHADOW, g.shadow),
            Msaa => place(&MSAA, g.msaa),
            EdgeFilter => {
                if g.smaa > 0 {
                    g.smaa.min(4) as i32 + 1
                } else {
                    i32::from(g.fxaa)
                }
            }
            Occlusion => g.hdao.min(4) as i32,
            ContactShadows => i32::from(g.contact_shadows),
            Reflections => i32::from(g.reflections),
            RayShadows => i32::from(g.ray_shadows),
            RayColours => i32::from(g.ray_colours),
            RayMagic => i32::from(g.ray_magic),
            RayMirrors => i32::from(g.ray_mirrors),
            Upscale => i32::from(g.upscale),
            Sharpen => i32::from(g.sharpen),
            Glow => i32::from(g.glow),
            MotionBlur => i32::from(g.motion_blur),
            SmoothMotion => i32::from(g.smooth_motion),
            DeepColour => i32::from(g.deep_colour),
            Mute => i32::from(a.mute),
            MuteAway => i32::from(a.mute_background),
            Id::Listening => a.output as i32,
            Night => i32::from(a.night),
            TextSize => exact(&with_own(&TEXT_SIZES, s.game.text_size), s.game.text_size),
            Id::ButtonPictures => s.game.button_pictures as i32,
            Id::SkipScenes => s.game.skip_scenes as i32,
            Master => a.master.min(100) as i32,
            Music => a.music.min(100) as i32,
            Effects => a.sfx.min(100) as i32,
            Voices => a.voice.min(100) as i32,
            Soundtrack => i32::from(s.game.music == MusicSet::Original),
            Id::VoiceLanguage => i32::from(s.game.voice == VoiceLanguage::Japanese),
            TextLanguage => {
                let own = Language::from_code(&s.game.text_language);
                LANGUAGES.iter().position(|&l| Some(l) == own).unwrap_or(0) as i32
            }
            SkipIntro => i32::from(s.game.skip_intro),
            Vibration => i32::from(s.gamepad.vibration),
            SwapConfirm => i32::from(s.gamepad.swap_confirm),
        }
    }

    /// The option set to the value `v` of those offered with the settings `offered` (a size or step of the player's own is
    /// among the choices).
    pub fn set(self, s: &mut Settings, offered: &Settings, facts: &Facts, v: i32) {
        let at = v.max(0) as usize;
        let on = v != 0;
        let bar = v.clamp(0, 100) as u32;
        let step = |steps: &[u32]| steps.get(at).or(steps.last()).copied().unwrap_or(0);
        match self {
            WindowSize => {
                if let Some(&(w, h)) = sizes(offered, facts).get(at) {
                    (s.window.width, s.window.height) = (w, h);
                }
            }
            FullScreen => s.window.fullscreen = on,
            Sync => {
                if let Some(m) = syncs(facts).get(at) {
                    s.graphics.present_mode = m.name().into();
                }
            }
            FrameLimit => {
                s.graphics.frame_limit = step(&with_own(&FRAME_LIMITS, offered.graphics.frame_limit));
            }
            VariableRate => s.graphics.variable_rate = on,
            KeepWide => s.graphics.wide_bars = on,
            RenderScale => {
                s.graphics.auto_scale = at == 0;
                let steps = with_own(&RENDER_SCALES, offered.graphics.render_scale);
                if let Some(&p) = at.checked_sub(1).and_then(|k| steps.get(k)) {
                    s.graphics.render_scale = p;
                }
            }
            Brightness => s.graphics.brightness = bar,
            Id::Preset => {
                if let Some(&p) = Preset::ALL.get(at) {
                    s.graphics = s.graphics.with_preset(p);
                }
            }
            TextureQuality => s.graphics.texture_quality = step(&TEXTURE_QUALITY),
            TextureEnlarge => s.graphics.texture_enlarge = at.min(2) as u32,
            Anisotropy => s.graphics.anisotropy = step(&ANISOTROPY),
            Shadow => s.graphics.shadow = step(&SHADOW),
            Msaa => s.graphics.msaa = step(&MSAA),
            EdgeFilter => {
                s.graphics.fxaa = at == 1;
                s.graphics.smaa = at.saturating_sub(1).min(4) as u32;
            }
            Occlusion => s.graphics.hdao = at.min(4) as u32,
            ContactShadows => s.graphics.contact_shadows = on,
            Reflections => s.graphics.reflections = on,
            RayShadows => s.graphics.ray_shadows = on,
            RayColours => s.graphics.ray_colours = on,
            RayMagic => s.graphics.ray_magic = on,
            RayMirrors => s.graphics.ray_mirrors = on,
            Upscale => s.graphics.upscale = on,
            Sharpen => s.graphics.sharpen = on,
            Glow => s.graphics.glow = on,
            MotionBlur => s.graphics.motion_blur = on,
            SmoothMotion => s.graphics.smooth_motion = on,
            DeepColour => s.graphics.deep_colour = on,
            Mute => s.audio.mute = on,
            MuteAway => s.audio.mute_background = on,
            Id::Listening => s.audio.output = crate::settings::Listening::ALL[at.min(2)],
            Night => s.audio.night = on,
            TextSize => s.game.text_size = step(&with_own(&TEXT_SIZES, offered.game.text_size)),
            Id::SkipScenes => s.game.skip_scenes = crate::settings::SkipScenes::ALL[at.min(2)],
            Id::ButtonPictures => s.game.button_pictures = crate::settings::ButtonPictures::ALL[at.min(3)],
            Master => s.audio.master = bar,
            Music => s.audio.music = bar,
            Effects => s.audio.sfx = bar,
            Voices => s.audio.voice = bar,
            Soundtrack => s.game.music = if on { MusicSet::Original } else { MusicSet::Arranged },
            Id::VoiceLanguage => {
                s.game.voice = if on { VoiceLanguage::Japanese } else { VoiceLanguage::English };
            }
            TextLanguage => {
                if let Some(l) = LANGUAGES.get(at) {
                    s.game.text_language = l.code().into();
                }
            }
            SkipIntro => s.game.skip_intro = on,
            Vibration => s.gamepad.vibration = on,
            SwapConfirm => {
                s.gamepad.swap_confirm = on;
                s.sync_swap(true);
            }
        }
    }

    /// Whether the option does something with the others as they are.
    pub fn enabled(self, s: &Settings, facts: &Facts) -> bool {
        let g = &s.graphics;
        match self {
            // (The rays' shadows take the place of the two.)
            Occlusion => g.msaa > 1 && !(facts.rays && g.ray_shadows),
            ContactShadows => !(facts.rays && g.ray_shadows),
            Reflections => !(facts.rays && g.ray_mirrors),
            RayShadows | RayColours | RayMagic | RayMirrors => facts.rays,
            Master | Music | Effects | Voices | Night | MuteAway | Id::Listening => !s.audio.mute,
            _ => true,
        }
    }

    /// What the remaster itself has (its highest quality), in words; none where that is no question of its look: the window,
    /// the display's rate, the volumes and the languages.
    pub fn remaster(self, facts: &Facts) -> Option<String> {
        if !self.is_of_the_remaster() {
            return None;
        }
        let s = Settings::remaster();
        let value = self.value(&s, facts);
        Some(match self.kind(&s, facts) {
            Kind::Switch => if value != 0 { "On" } else { "Off" }.to_owned(),
            Kind::Bar => value.to_string(),
            Kind::Choice(c) => c.get(value as usize)?.english.clone(),
        })
    }

    fn is_of_the_remaster(self) -> bool {
        !matches!(
            self,
            WindowSize
                | FullScreen
                | Sync
                | FrameLimit
                | VariableRate
                | KeepWide
                | Id::Preset
                | Mute
                | MuteAway
                | Master
                | Music
                | Effects
                | Voices
                | Id::VoiceLanguage
                | TextLanguage
                | Vibration
        )
    }

    /// Whether the setting is as the remaster has it (or it is no question of that).
    pub fn as_remaster(self, s: &Settings, facts: &Facts) -> bool {
        let own = match self.kind(s, facts) {
            Kind::Switch => if self.value(s, facts) != 0 { "On" } else { "Off" }.to_owned(),
            Kind::Bar => self.value(s, facts).to_string(),
            Kind::Choice(c) => {
                c.get(self.value(s, facts) as usize).map(|t| t.english.clone()).unwrap_or_default()
            }
        };
        self.remaster(facts).is_none_or(|r| r == own)
    }

    /// The setting made as the remaster has it.
    pub fn set_as_remaster(self, s: &mut Settings, facts: &Facts) {
        if self.is_of_the_remaster() {
            let remaster = Settings::remaster();
            self.set(s, &remaster, facts, self.value(&remaster, facts));
        }
    }

    /// Whether Default gives the value back in the game's menu (the remaster leaves its display's alone: 6fcca0's −1).
    fn has_default(self) -> bool {
        !matches!(
            self,
            WindowSize | FullScreen | Sync | FrameLimit | Id::Preset | Id::VoiceLanguage | TextLanguage
        )
    }
}

/// The rows a preset sets.
const PRESET_IDS: [Id; 8] =
    [TextureQuality, TextureEnlarge, Anisotropy, Shadow, Msaa, EdgeFilter, Occlusion, Sharpen];

/// The game's menu's pages, for a game running in `lang`.
pub fn esc_pages(s: &Settings, facts: &Facts, lang: Language) -> EscPages {
    let defaults = Settings::default();
    let row = |id: Id| {
        let words = |t: &Text| t.words(lang);
        EscRow {
            id: id.number(),
            label: words(&id.label()),
            help: words(&id.help()),
            kind: match id.kind(s, facts) {
                Kind::Bar => EscKind::Bar,
                Kind::Switch => EscKind::Spinner(vec![Words::Line(0x263), Words::Line(0x262)]),
                Kind::Choice(c) if id == WindowSize => EscKind::List(c.iter().map(words).collect()),
                Kind::Choice(c) => EscKind::Spinner(c.iter().map(words).collect()),
            },
            value: id.value(s, facts),
            default: id.has_default().then(|| {
                // (The steps offered go by the value in use: the default's place among those.)
                match id {
                    RenderScale => {
                        let steps = with_own(&RENDER_SCALES, s.graphics.render_scale);
                        1 + exact(&steps, defaults.graphics.render_scale)
                    }
                    _ => id.value(&defaults, facts),
                }
            }),
        }
    };
    let video: Vec<Id> = DISPLAY.iter().chain(&PICTURE).copied().collect();
    let at = |id: Id| video.iter().position(|&v| v == id).unwrap_or(0);
    let presets = aerugo_sim::flash::escmenu::Presets {
        row: at(Id::Preset),
        sets: Preset::ALL
            .iter()
            .map(|&p| {
                let set = Settings { graphics: s.graphics.with_preset(p), ..s.clone() };
                PRESET_IDS.iter().map(|&id| (at(id), id.value(&set, facts) as usize)).collect()
            })
            .collect(),
    };
    let title = ours("Game", ["Jeu", "Juego", "Spiel", "Gioco"]);
    let help = ours(
        "Languages, the start and the gamepad",
        [
            "Langues, démarrage et manette",
            "Idiomas, inicio y mando",
            "Sprachen, Start und Gamepad",
            "Lingue, avvio e controller",
        ],
    );
    let own = |t: Text| match t.words(lang) {
        Words::Own(s) => s,
        Words::Line(_) => t.english,
    };
    EscPages {
        audio: SOUND.iter().map(|&id| row(id)).collect(),
        video: video.iter().map(|&id| row(id)).collect(),
        game_title: own(title),
        game_help: own(help),
        game: GAME.iter().map(|&id| row(id)).collect(),
        presets: Some(presets),
    }
}

/// A row of the game's menu has a new value; `offered`: the settings its rows were made from.
pub fn set_from_esc(s: &mut Settings, offered: &Settings, facts: &Facts, number: u16, v: i32) {
    match Id::from_number(number) {
        // (Its rows come with it, each by its own number; alone it would undo a row changed after it.)
        Some(Id::Preset) => {}
        Some(id) => id.set(s, offered, facts, v),
        None => log::error!("GAP: the Esc menu's setting {number} is none of the list's"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            sizes: vec![(1920, 1080), (1280, 720), (3440, 1440)],
            sync: PresentMode::ALL.to_vec(),
            rays: true,
        }
    }

    fn all() -> impl Iterator<Item = Id> {
        Section::ALL.into_iter().flat_map(|s| s.ids().iter().copied())
    }

    #[test]
    fn every_option_is_in_both_places_once() {
        let pages = esc_pages(&Settings::default(), &facts(), Language::English);
        let mut game: Vec<u16> =
            pages.audio.iter().chain(&pages.video).chain(&pages.game).map(|r| r.id).collect();
        let mut launcher: Vec<u16> = all().map(Id::number).collect();
        game.sort_unstable();
        launcher.sort_unstable();
        assert_eq!(game, launcher);
        launcher.dedup();
        assert_eq!(game.len(), launcher.len());
        assert_eq!(launcher.len(), Id::ButtonPictures.number() as usize + 1, "an option in no section");
    }

    /// What Aerugo changes of the remaster without being asked is this and no more; the button takes all of it back.
    #[test]
    fn the_defaults_are_the_remasters_but_for_these() {
        let f = facts();
        let mut s = Settings::default();
        let changed: Vec<Id> = all().filter(|id| !id.as_remaster(&s, &f)).collect();
        assert_eq!(changed, [TextureEnlarge, SmoothMotion, DeepColour, Id::SkipScenes, SwapConfirm]);
        s.graphics.render_scale = 75;
        s.graphics.hdao = 4;
        all().for_each(|id| id.set_as_remaster(&mut s, &f));
        assert!(all().all(|id| id.as_remaster(&s, &f)));
        assert_eq!(Occlusion.remaster(&f).as_deref(), Some("High"));
        assert_eq!(WindowSize.remaster(&f), None);
    }

    /// Every value offered is taken and read back the same.
    #[test]
    fn values_go_in_and_come_back() {
        let f = facts();
        for id in all() {
            let s = Settings::default();
            let n = match id.kind(&s, &f) {
                Kind::Switch => 2,
                Kind::Bar => 101,
                Kind::Choice(c) if id == Id::Preset => c.len() as i32 - 1,
                Kind::Choice(c) => c.len() as i32,
            };
            assert!((0..n).contains(&id.value(&s, &f)), "{id:?}");
            for v in 0..n {
                let offered_with = s.clone();
                let mut s = s.clone();
                let offered = match id.kind(&s, &f) {
                    Kind::Choice(c) => Some(c[v as usize].english.clone()),
                    _ => None,
                };
                id.set(&mut s, &offered_with, &f, v);
                match (id.kind(&s, &f), offered) {
                    // (A size or step of the player's own is no longer offered once another is taken.)
                    (Kind::Choice(c), Some(name)) => {
                        assert_eq!(c[id.value(&s, &f) as usize].english, name, "{id:?}")
                    }
                    _ => assert_eq!(id.value(&s, &f), v, "{id:?}"),
                }
            }
        }
    }

    #[test]
    fn a_change_in_the_games_menu_is_the_settings() {
        let f = facts();
        let mut s = Settings::default();
        for (id, v) in [(SwapConfirm, 1), (Soundtrack, 1), (Master, 30), (Occlusion, 1), (FullScreen, 1)] {
            let offered = s.clone();
            set_from_esc(&mut s, &offered, &f, id.number(), v);
            assert_eq!(id.value(&s, &f), v);
        }
        assert_eq!(&s.game.key_bindings[18..20], &[13, 12]);
        let pages = esc_pages(&s, &f, Language::English);
        assert_eq!(pages.audio.iter().find(|r| r.id == Master.number()).unwrap().value, 30);
    }

    #[test]
    fn a_preset_is_the_values_it_sets() {
        let f = facts();
        for (k, p) in Preset::ALL.into_iter().enumerate() {
            let mut s = Settings::default();
            Id::Preset.set(&mut s, &Settings::default(), &f, k as i32);
            assert_eq!(s.graphics.preset(), Some(p));
            let pages = esc_pages(&s, &f, Language::English);
            let presets = pages.presets.unwrap();
            assert_eq!(pages.video[presets.row].value, k as i32);
            for &(row, v) in &presets.sets[k] {
                assert_eq!(pages.video[row].value, v as i32, "{p:?}, row {row}");
            }
        }
        // A size of the player's own is offered with the display's.
        let mut s = Settings::default();
        s.window.width = 1111;
        let Kind::Choice(c) = WindowSize.kind(&s, &f) else { panic!() };
        assert_eq!(c.len(), 4);
    }
}
