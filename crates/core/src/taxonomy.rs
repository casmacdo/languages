use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCategory {
    GenderAgreement,
    NumberAgreement,
    AuxEtreAvoir,
    PastParticipleAgreement,
    TenseImparfaitVsPc,
    TenseFutureConditional,
    SubjunctiveTrigger,
    PronounPlacement,
    PronounYEn,
    RelativePronoun,
    PrepositionVerb,
    PrepositionPlace,
    ArticlePartitive,
    NegationStructure,
    WordOrder,
    FalseFriend,
    CollocationUnnatural,
    RegisterMismatch,
    SpokenContractionMissed,
    LiaisonElision,
    ListeningSegmentation,
    LexicalGap,
    VerbConjugation,
    PronunciationClarity,
}

impl ErrorCategory {
    pub const ALL: &'static [ErrorCategory] = &[
        Self::GenderAgreement,
        Self::NumberAgreement,
        Self::AuxEtreAvoir,
        Self::PastParticipleAgreement,
        Self::TenseImparfaitVsPc,
        Self::TenseFutureConditional,
        Self::SubjunctiveTrigger,
        Self::PronounPlacement,
        Self::PronounYEn,
        Self::RelativePronoun,
        Self::PrepositionVerb,
        Self::PrepositionPlace,
        Self::ArticlePartitive,
        Self::NegationStructure,
        Self::WordOrder,
        Self::FalseFriend,
        Self::CollocationUnnatural,
        Self::RegisterMismatch,
        Self::SpokenContractionMissed,
        Self::LiaisonElision,
        Self::ListeningSegmentation,
        Self::LexicalGap,
        Self::VerbConjugation,
        Self::PronunciationClarity,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GenderAgreement => "gender_agreement",
            Self::NumberAgreement => "number_agreement",
            Self::AuxEtreAvoir => "aux_etre_avoir",
            Self::PastParticipleAgreement => "past_participle_agreement",
            Self::TenseImparfaitVsPc => "tense_imparfait_vs_pc",
            Self::TenseFutureConditional => "tense_future_conditional",
            Self::SubjunctiveTrigger => "subjunctive_trigger",
            Self::PronounPlacement => "pronoun_placement",
            Self::PronounYEn => "pronoun_y_en",
            Self::RelativePronoun => "relative_pronoun",
            Self::PrepositionVerb => "preposition_verb",
            Self::PrepositionPlace => "preposition_place",
            Self::ArticlePartitive => "article_partitive",
            Self::NegationStructure => "negation_structure",
            Self::WordOrder => "word_order",
            Self::FalseFriend => "false_friend",
            Self::CollocationUnnatural => "collocation_unnatural",
            Self::RegisterMismatch => "register_mismatch",
            Self::SpokenContractionMissed => "spoken_contraction_missed",
            Self::LiaisonElision => "liaison_elision",
            Self::ListeningSegmentation => "listening_segmentation",
            Self::LexicalGap => "lexical_gap",
            Self::VerbConjugation => "verb_conjugation",
            Self::PronunciationClarity => "pronunciation_clarity",
        }
    }

    pub fn json_schema() -> Value {
        let values: Vec<&'static str> = Self::ALL.iter().map(|c| c.as_str()).collect();
        json!({
            "type": "string",
            "enum": values,
            "description": "Canonical French learner error taxonomy category"
        })
    }
}

impl fmt::Display for ErrorCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ErrorCategory {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .iter()
            .copied()
            .find(|c| c.as_str() == s)
            .ok_or_else(|| format!("unknown error category: {s}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taxonomy_contains_24_canonical_categories() {
        assert_eq!(ErrorCategory::ALL.len(), 24);
        for &cat in ErrorCategory::ALL {
            let json_str = serde_json::to_string(&cat).unwrap();
            assert_eq!(json_str, format!("\"{}\"", cat.as_str()));
            let roundtrip: ErrorCategory = serde_json::from_str(&json_str).unwrap();
            assert_eq!(roundtrip, cat);
            assert_eq!(cat.as_str().parse::<ErrorCategory>().unwrap(), cat);
        }
    }

    #[test]
    fn json_schema_lists_all_categories() {
        let schema = ErrorCategory::json_schema();
        assert_eq!(schema["type"], "string");
        let variants = schema["enum"].as_array().unwrap();
        assert_eq!(variants.len(), 24);
        assert_eq!(variants[0], "gender_agreement");
        assert_eq!(variants[23], "pronunciation_clarity");
    }
}
