//! The public model/voice/language registry.
//!
//! These identifiers are the component contract (`DESIGN.md` sections 5.1-5.4).
//! The registry is the single place where canonical names, aliases, model
//! repositories and capability flags live; the CLI, the JSONL protocol and the
//! 4D component all read from it.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Variant {
    Base,
    CustomVoice,
    VoiceDesign,
}

impl Variant {
    pub fn as_str(self) -> &'static str {
        match self {
            Variant::Base => "base",
            Variant::CustomVoice => "custom_voice",
            Variant::VoiceDesign => "voice_design",
        }
    }

    pub fn parse(value: &str) -> Option<Variant> {
        match value.to_ascii_lowercase().replace('-', "_").as_str() {
            "base" => Some(Variant::Base),
            "customvoice" | "custom_voice" | "custom" | "preset" => Some(Variant::CustomVoice),
            "voicedesign" | "voice_design" | "design" => Some(Variant::VoiceDesign),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    CustomVoice,
    VoiceDesign,
    VoiceCloneIcl,
    VoiceCloneXVector,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::CustomVoice => "custom",
            Mode::VoiceDesign => "design",
            Mode::VoiceCloneIcl => "clone",
            Mode::VoiceCloneXVector => "clone_x_vector",
        }
    }

    pub fn parse(value: &str) -> Option<Mode> {
        match value.to_ascii_lowercase().as_str() {
            "custom" | "custom_voice" | "customvoice" | "preset" => Some(Mode::CustomVoice),
            "design" | "voice_design" | "voicedesign" | "instruct" => Some(Mode::VoiceDesign),
            "clone" | "icl" | "clone_icl" => Some(Mode::VoiceCloneIcl),
            "x_vector" | "xvector" | "clone_x_vector" | "clone-x-vector" => {
                Some(Mode::VoiceCloneXVector)
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Capabilities {
    pub preset_voice: bool,
    pub voice_design: bool,
    pub voice_clone_icl: bool,
    pub voice_clone_x_vector: bool,
    pub streaming: bool,
}

#[derive(Debug, Clone)]
pub struct ModelSpec {
    pub id: &'static str,
    pub repository: &'static str,
    pub variant: Variant,
    pub parameter_size: &'static str,
    pub approx_bytes: u64,
}

impl ModelSpec {
    pub fn capabilities(&self) -> Capabilities {
        match self.variant {
            Variant::Base => Capabilities {
                preset_voice: false,
                voice_design: false,
                voice_clone_icl: true,
                voice_clone_x_vector: true,
                streaming: true,
            },
            Variant::CustomVoice => Capabilities {
                preset_voice: true,
                voice_design: false,
                voice_clone_icl: false,
                voice_clone_x_vector: false,
                streaming: true,
            },
            Variant::VoiceDesign => Capabilities {
                preset_voice: false,
                voice_design: true,
                voice_clone_icl: false,
                voice_clone_x_vector: false,
                streaming: true,
            },
        }
    }

    /// The mode to use when `--mode` is omitted and the model is unambiguous.
    pub fn default_mode(&self) -> Option<Mode> {
        match self.variant {
            Variant::CustomVoice => Some(Mode::CustomVoice),
            Variant::VoiceDesign => Some(Mode::VoiceDesign),
            Variant::Base => None,
        }
    }
}

pub const MODELS: [ModelSpec; 5] = [
    ModelSpec {
        id: "0.6B-Base",
        repository: "Qwen/Qwen3-TTS-12Hz-0.6B-Base",
        variant: Variant::Base,
        parameter_size: "0.6B",
        approx_bytes: 2_494_000_000,
    },
    ModelSpec {
        id: "0.6B-CustomVoice",
        repository: "Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice",
        variant: Variant::CustomVoice,
        parameter_size: "0.6B",
        approx_bytes: 2_494_000_000,
    },
    ModelSpec {
        id: "1.7B-Base",
        repository: "Qwen/Qwen3-TTS-12Hz-1.7B-Base",
        variant: Variant::Base,
        parameter_size: "1.7B",
        approx_bytes: 4_600_000_000,
    },
    ModelSpec {
        id: "1.7B-CustomVoice",
        repository: "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice",
        variant: Variant::CustomVoice,
        parameter_size: "1.7B",
        approx_bytes: 4_600_000_000,
    },
    ModelSpec {
        id: "1.7B-VoiceDesign",
        repository: "Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign",
        variant: Variant::VoiceDesign,
        parameter_size: "1.7B",
        approx_bytes: 4_500_000_000,
    },
];

pub const DEFAULT_MODEL: &str = "0.6B-CustomVoice";

/// Files every installed model directory must contain. The upstream Rust
/// backend loads the text tokenizer, the talker weights and the speech
/// tokenizer from these paths.
pub const REQUIRED_FILES: [&str; 8] = [
    "config.json",
    "generation_config.json",
    "tokenizer_config.json",
    "vocab.json",
    "merges.txt",
    "model.safetensors",
    "speech_tokenizer/config.json",
    "speech_tokenizer/model.safetensors",
];

/// Extra files some upstream revisions ship; a missing one is not fatal.
pub const OPTIONAL_FILES: [&str; 3] = [
    "tokenizer.json",
    "speech_tokenizer/preprocessor_config.json",
    "speech_tokenizer/configuration.json",
];

pub fn find_model(id: &str) -> Option<&'static ModelSpec> {
    let wanted = id.trim();
    MODELS
        .iter()
        .find(|model| model.id.eq_ignore_ascii_case(wanted))
        .or_else(|| {
            MODELS
                .iter()
                .find(|model| model.repository.eq_ignore_ascii_case(wanted))
        })
}

pub fn model_ids() -> Vec<&'static str> {
    MODELS.iter().map(|model| model.id).collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct LanguageInfo {
    pub name: &'static str,
    pub code: &'static str,
    pub aliases: &'static [&'static str],
}

pub const LANGUAGES: [LanguageInfo; 10] = [
    LanguageInfo { name: "Chinese", code: "zh", aliases: &["cn", "cmn", "mandarin", "zho"] },
    LanguageInfo { name: "English", code: "en", aliases: &["eng"] },
    LanguageInfo { name: "Japanese", code: "ja", aliases: &["jp", "jpn"] },
    LanguageInfo { name: "Korean", code: "ko", aliases: &["kor"] },
    LanguageInfo { name: "German", code: "de", aliases: &["deu", "ger"] },
    LanguageInfo { name: "French", code: "fr", aliases: &["fra", "fre"] },
    LanguageInfo { name: "Russian", code: "ru", aliases: &["rus"] },
    LanguageInfo { name: "Portuguese", code: "pt", aliases: &["por"] },
    LanguageInfo { name: "Spanish", code: "es", aliases: &["spa"] },
    LanguageInfo { name: "Italian", code: "it", aliases: &["ita"] },
];

/// Normalize a language name or ISO code to the canonical name.
pub fn canonical_language(value: &str) -> Option<&'static str> {
    let needle = value.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    for language in LANGUAGES.iter() {
        if language.name.eq_ignore_ascii_case(&needle) || language.code == needle {
            return Some(language.name);
        }
        if language
            .aliases
            .iter()
            .any(|alias| alias.eq_ignore_ascii_case(&needle))
        {
            return Some(language.name);
        }
    }
    None
}

pub fn language_names() -> Vec<&'static str> {
    LANGUAGES.iter().map(|language| language.name).collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct SpeakerInfo {
    /// Canonical public identifier, e.g. `Uncle_Fu`.
    pub id: &'static str,
    /// Display name.
    pub name: &'static str,
    /// The speaker's strongest language, from the published model card.
    pub native_language: &'static str,
    pub description: &'static str,
    /// Accepted input aliases (lowercase, in addition to `id`).
    pub aliases: &'static [&'static str],
}

/// The nine preset speakers of the CustomVoice model family
/// (`DESIGN.md` section 5.3). The set is a property of the model family, not
/// of a backend build, so it is verified against the model card at release
/// time and then treated as contract.
pub const SPEAKERS: [SpeakerInfo; 9] = [
    SpeakerInfo {
        id: "Vivian",
        name: "Vivian",
        native_language: "Chinese",
        description: "Bright, lively young female voice",
        aliases: &[],
    },
    SpeakerInfo {
        id: "Serena",
        name: "Serena",
        native_language: "Chinese",
        description: "Warm, natural female voice",
        aliases: &[],
    },
    SpeakerInfo {
        id: "Uncle_Fu",
        name: "Uncle Fu",
        native_language: "Chinese",
        description: "Mature, low-pitched male voice",
        aliases: &["unclefu", "uncle-fu"],
    },
    SpeakerInfo {
        id: "Dylan",
        name: "Dylan",
        native_language: "Chinese",
        description: "Youthful male voice with a Beijing accent",
        aliases: &[],
    },
    SpeakerInfo {
        id: "Eric",
        name: "Eric",
        native_language: "Chinese",
        description: "Lively male voice with a Chengdu accent",
        aliases: &[],
    },
    SpeakerInfo {
        id: "Ryan",
        name: "Ryan",
        native_language: "English",
        description: "Clear, confident male narrator",
        aliases: &[],
    },
    SpeakerInfo {
        id: "Aiden",
        name: "Aiden",
        native_language: "English",
        description: "Calm, steady male voice",
        aliases: &[],
    },
    SpeakerInfo {
        id: "Ono_Anna",
        name: "Ono Anna",
        native_language: "Japanese",
        description: "Playful, light female voice",
        aliases: &["onoanna", "ono-anna"],
    },
    SpeakerInfo {
        id: "Sohee",
        name: "Sohee",
        native_language: "Korean",
        description: "Gentle, expressive female voice",
        aliases: &[],
    },
];

/// Normalize a speaker name to its canonical identifier.
pub fn canonical_speaker(value: &str) -> Option<&'static str> {
    let needle = value.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    for speaker in SPEAKERS.iter() {
        if speaker.id.eq_ignore_ascii_case(&needle)
            || speaker.name.eq_ignore_ascii_case(&needle)
            || speaker.aliases.iter().any(|alias| *alias == needle)
        {
            return Some(speaker.id);
        }
    }
    None
}

pub fn speaker_info(id: &str) -> Option<&'static SpeakerInfo> {
    SPEAKERS
        .iter()
        .find(|speaker| speaker.id.eq_ignore_ascii_case(id))
}
