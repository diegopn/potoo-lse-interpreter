// Contextual words used by the parser. These do not restrict identifiers.
macro_rules! language_catalog {
    (commands [$($command:ident => $word:literal),* $(,)?], functions [$($function:ident),* $(,)?]) => {
        #[allow(dead_code)]
        pub(crate) mod keyword {
            $(pub const $command: &str = $word;)*
            $(pub const $function: &str = stringify!($function);)*
            pub mod leading {
                $(pub const $command: &str = concat!(" ", $word);)*
                $(pub const $function: &str = concat!(" ", stringify!($function));)*
            }
            pub mod trailing {
                $(pub const $command: &str = concat!($word, " ");)*
                $(pub const $function: &str = concat!(stringify!($function), " ");)*
            }
            pub mod surrounded {
                $(pub const $command: &str = concat!(" ", $word, " ");)*
                $(pub const $function: &str = concat!(" ", stringify!($function), " ");)*
            }
        }
        /// Contextual commands and built-in names recognized by the language.
        pub const LANGUAGE_KEYWORDS: &[&str] = &[$($word,)* $(stringify!($function),)*];
        /// Built-in functions recognized by the language.
        pub const BUILTIN_FUNCTIONS: &[&str] = &[$(stringify!($function),)*];
    };
}

language_catalog!(
    commands [
        AFFICHER => "AFFICHER",
        LIRE => "LIRE",
        CHAINE => "CHAINE",
        BOOLEEN => "BOOLEEN",
        TABLEAU => "TABLEAU",
        SI => "SI",
        ALORS => "ALORS",
        SINON => "SINON",
        DEBUT => "DEBUT",
        FIN => "FIN",
        ALLER_EN => "ALLER EN",
        FAIRE => "FAIRE",
        POUR => "POUR",
        PAS => "PAS",
        JUSQUA => "JUSQUA",
        TANT_QUE => "TANT QUE",
        PAUSE => "PAUSE",
        LIBERER => "LIBERER",
        PROCEDURE => "PROCEDURE",
        LOCAL => "LOCAL",
        RESULTAT => "RESULTAT",
        RETOUR => "RETOUR",
        GARER => "GARER",
        CHARGER => "CHARGER",
        SUPPRIMER => "SUPPRIMER",
        EXECUTER => "EXECUTER",
        FORME => "FORME",
        PAGE => "PAGE",
        MOTIF => "MOTIF",
        ET => "ET",
        OU => "OU",
        NON => "NON",
        VRAI => ".VRAI.",
        FAUX => ".FAUX.",
        TERMINER => "TERMINER",
        TRACE => "TRACE",
        INSERER => "INSERER",
        CADRER => "CADRER",
        TRANSFERER => "TRANSFERER",
        MARGER => "MARGER",
        ALLUMER => "ALLUMER",
        ETEINDRE => "ETEINDRE",
        NETTOYER => "NETTOYER",
        CIBLE => "CIBLE",
    ],
    functions [
        ABS,
        AFX,
        AFY,
        ALE,
        ATG,
        CCA,
        CNB,
        COS,
        DAT,
        ENT,
        EQC,
        EQN,
        EXP,
        GRL,
        HOM,
        ICH,
        IND,
        LGN,
        LGR,
        MAT,
        MCH,
        MTF,
        NIV,
        POS,
        PTR,
        RAC,
        RCC,
        REF,
        REP,
        ROT,
        SCH,
        SIN,
        SKP,
        SMO,
        SMX,
        SMY,
        TAN,
        TEM,
        TMA,
        TMI,
        TRN,
        TYP,
        TZL,
        VEC,
        VEQ,
        VEX,
        VEY,
    ]
);

/// This dialect permits contextual identifiers.
pub const RESERVED_WORDS: &[&str] = &[];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contextual_words_and_builtins_share_the_editor_catalog() {
        assert!(RESERVED_WORDS.is_empty());
        assert!(LANGUAGE_KEYWORDS.contains(&"TANT QUE"));
        assert!(LANGUAGE_KEYWORDS.contains(&"ALLER EN"));
        assert!(
            BUILTIN_FUNCTIONS
                .iter()
                .all(|name| LANGUAGE_KEYWORDS.contains(name))
        );
    }
    #[test]
    fn catalogs_have_unique_names() {
        for names in [LANGUAGE_KEYWORDS, BUILTIN_FUNCTIONS, RESERVED_WORDS] {
            let unique: std::collections::HashSet<_> =
                names.iter().map(|name| name.to_ascii_uppercase()).collect();
            assert_eq!(unique.len(), names.len());
        }
    }
}
