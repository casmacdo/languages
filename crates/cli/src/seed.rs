use chrono::Utc;
use regex::Regex;
use reqwest::Client;
use tutor_core::models::{
    CefrBand, Item, ItemType, LearnerProfile, PodcastFeed, Register, SeedPayload,
};

pub const DEFAULT_MARCHES_RSS: &str = "https://marchesenmouvement.podbean.com/feed.xml";

pub async fn resolve_marches_rss_url(http: &Client, override_url: Option<&str>) -> String {
    if let Some(u) = override_url {
        return u.to_string();
    }
    if let Ok(resp) = http
        .get("https://marchesenmouvement.podbean.com")
        .send()
        .await
    {
        if let Ok(html) = resp.text().await {
            if let Ok(re) = Regex::new(
                r#"<link[^>]+type=["']application/rss\+xml["'][^>]+href=["']([^"']+)["']"#,
            ) {
                if let Some(cap) = re.captures(&html) {
                    if let Some(m) = cap.get(1) {
                        return m.as_str().to_string();
                    }
                }
            }
        }
    }
    DEFAULT_MARCHES_RSS.to_string()
}

pub fn build_seed_payload(marches_rss_url: String) -> SeedPayload {
    let now = Utc::now();
    let profile = LearnerProfile {
        target_dialect: "fr-QC".to_string(),
        cefr_estimate: CefrBand::B1,
        topics: vec![
            "markets".to_string(),
            "finance".to_string(),
            "everyday conversation".to_string(),
        ],
        daily_minutes: 20,
        fsrs_weights_json: None,
        desired_retention: 0.90,
        updated_at: now,
    };

    let mut items = Vec::with_capacity(240);
    items.extend(seed_words());
    items.extend(seed_chunks());
    items.extend(seed_grammar());

    let feeds = vec![
        PodcastFeed {
            id: "feed_marches_en_mouvement".to_string(),
            name: "Les marchés en mouvement".to_string(),
            rss_url: marches_rss_url,
            dialect: "fr-QC".to_string(),
            enabled: true,
            last_polled_at: None,
        },
        PodcastFeed {
            id: "feed_investi".to_string(),
            name: "Investi".to_string(),
            rss_url: "https://feeds.placeholder.invalid/investi-fr-qc.xml".to_string(),
            dialect: "fr-QC".to_string(),
            enabled: false,
            last_polled_at: None,
        },
    ];

    SeedPayload {
        profile,
        items,
        feeds,
    }
}

fn word(
    idx: usize,
    french: &str,
    lemma_key: &str,
    spoken_form: Option<&str>,
    english: &str,
    register: Register,
    cefr_band: CefrBand,
) -> Item {
    Item {
        id: format!("w_{idx:04}"),
        item_type: ItemType::Word,
        french: french.to_string(),
        lemma_key: lemma_key.to_string(),
        spoken_form: spoken_form.map(str::to_string),
        english: english.to_string(),
        register,
        cefr_band,
        grammar_cluster: None,
        frequency_rank: Some(idx as i64),
    }
}

fn chunk(
    idx: usize,
    french: &str,
    lemma_key: &str,
    spoken_form: Option<&str>,
    english: &str,
    register: Register,
    cefr_band: CefrBand,
) -> Item {
    Item {
        id: format!("c_{idx:04}"),
        item_type: ItemType::Chunk,
        french: french.to_string(),
        lemma_key: lemma_key.to_string(),
        spoken_form: spoken_form.map(str::to_string),
        english: english.to_string(),
        register,
        cefr_band,
        grammar_cluster: None,
        frequency_rank: Some(idx as i64),
    }
}

type SeedLexRow = (
    &'static str,
    &'static str,
    Option<&'static str>,
    &'static str,
    Register,
    CefrBand,
);
type SeedGrammarRow = (
    &'static str,
    &'static str,
    Option<&'static str>,
    &'static str,
    Register,
    CefrBand,
    &'static str,
);

#[allow(clippy::too_many_arguments)]
fn grammar(
    idx: usize,
    french: &str,
    lemma_key: &str,
    spoken_form: Option<&str>,
    english: &str,
    register: Register,
    cefr_band: CefrBand,
    cluster: &str,
) -> Item {
    Item {
        id: format!("g_{idx:04}"),
        item_type: ItemType::Grammar,
        french: french.to_string(),
        lemma_key: lemma_key.to_string(),
        spoken_form: spoken_form.map(str::to_string),
        english: english.to_string(),
        register,
        cefr_band,
        grammar_cluster: Some(cluster.to_string()),
        frequency_rank: Some(idx as i64),
    }
}

fn seed_words() -> Vec<Item> {
    use CefrBand::*;
    use Register::*;
    let raw: &[SeedLexRow] = &[
        ("être", "être", None, "to be", Neutral, A1),
        ("avoir", "avoir", None, "to have", Neutral, A1),
        ("faire", "faire", None, "to do / make", Neutral, A1),
        ("aller", "aller", None, "to go", Neutral, A1),
        ("dire", "dire", None, "to say / tell", Neutral, A1),
        (
            "pouvoir",
            "pouvoir",
            None,
            "to be able to / can",
            Neutral,
            A1,
        ),
        ("vouloir", "vouloir", None, "to want", Neutral, A1),
        ("devoir", "devoir", None, "to have to / must", Neutral, A1),
        ("savoir", "savoir", None, "to know (fact)", Neutral, A1),
        (
            "falloir",
            "falloir",
            Some("faut"),
            "to be necessary",
            Neutral,
            A2,
        ),
        ("voir", "voir", None, "to see", Neutral, A1),
        ("venir", "venir", None, "to come", Neutral, A1),
        ("prendre", "prendre", None, "to take", Neutral, A1),
        ("donner", "donner", None, "to give", Neutral, A1),
        ("parler", "parler", None, "to speak", Neutral, A1),
        ("mettre", "mettre", None, "to put", Neutral, A1),
        (
            "passer",
            "passer",
            None,
            "to pass / spend time",
            Neutral,
            A1,
        ),
        ("trouver", "trouver", None, "to find", Neutral, A1),
        ("penser", "penser", None, "to think", Neutral, A1),
        ("croire", "croire", None, "to believe", Neutral, A2),
        (
            "comprendre",
            "comprendre",
            None,
            "to understand",
            Neutral,
            A1,
        ),
        ("rester", "rester", None, "to stay", Neutral, A1),
        (
            "arriver",
            "arriver",
            None,
            "to arrive / happen",
            Neutral,
            A1,
        ),
        ("sembler", "sembler", None, "to seem", Neutral, B1),
        ("devenir", "devenir", None, "to become", Neutral, A2),
        ("tenir", "tenir", None, "to hold", Neutral, A2),
        ("suivre", "suivre", None, "to follow", Neutral, A2),
        (
            "connaître",
            "connaître",
            None,
            "to know (person/place)",
            Neutral,
            A2,
        ),
        (
            "attendre",
            "attendre",
            None,
            "to wait / expect",
            Neutral,
            A2,
        ),
        ("entendre", "entendre", None, "to hear", Neutral, A2),
        ("chercher", "chercher", None, "to look for", Neutral, A1),
        ("montrer", "montrer", None, "to show", Neutral, A2),
        ("continuer", "continuer", None, "to continue", Neutral, A2),
        ("commencer", "commencer", None, "to start", Neutral, A1),
        ("changer", "changer", None, "to change", Neutral, A2),
        ("augmenter", "augmenter", None, "to increase", Neutral, B1),
        (
            "baisser",
            "baisser",
            None,
            "to decrease / drop",
            Neutral,
            B1,
        ),
        ("monter", "monter", None, "to go up / rise", Neutral, A2),
        ("descendre", "descendre", None, "to go down", Neutral, A2),
        ("investir", "investir", None, "to invest", Neutral, B1),
        ("acheter", "acheter", None, "to buy", Neutral, A1),
        ("vendre", "vendre", None, "to sell", Neutral, A2),
        ("payer", "payer", None, "to pay", Neutral, A1),
        ("gagner", "gagner", None, "to earn / win", Neutral, A2),
        ("perdre", "perdre", None, "to lose", Neutral, A2),
        ("prêter", "prêter", None, "to lend", Neutral, B1),
        ("emprunter", "emprunter", None, "to borrow", Neutral, B1),
        ("épargner", "épargner", None, "to save money", Neutral, B1),
        (
            "prévoir",
            "prévoir",
            None,
            "to forecast / plan",
            Neutral,
            B1,
        ),
        ("analyser", "analyser", None, "to analyze", Neutral, B1),
        ("expliquer", "expliquer", None, "to explain", Neutral, A2),
        ("annoncer", "annoncer", None, "to announce", Neutral, B1),
        ("décider", "décider", None, "to decide", Neutral, A2),
        ("réduire", "réduire", None, "to reduce", Neutral, B1),
        (
            "maintenir",
            "maintenir",
            None,
            "to maintain / hold steady",
            Neutral,
            B2,
        ),
        ("atteindre", "atteindre", None, "to reach", Neutral, B1),
        ("dépasser", "dépasser", None, "to exceed", Neutral, B1),
        ("subir", "subir", None, "to undergo / suffer", Neutral, B2),
        (
            "profiter",
            "profiter",
            None,
            "to take advantage / benefit",
            Neutral,
            B1,
        ),
        ("éviter", "éviter", None, "to avoid", Neutral, B1),
        ("marché", "marché", None, "market", Neutral, B1),
        ("taux", "taux", None, "rate", Neutral, B1),
        ("banque", "banque", None, "bank", Neutral, A2),
        ("économie", "économie", None, "economy", Neutral, B1),
        ("inflation", "inflation", None, "inflation", Neutral, B1),
        (
            "action",
            "action",
            None,
            "stock / share / action",
            Neutral,
            B1,
        ),
        (
            "obligation",
            "obligation",
            None,
            "bond / obligation",
            Neutral,
            B2,
        ),
        (
            "rendement",
            "rendement",
            None,
            "yield / return",
            Neutral,
            B2,
        ),
        ("croissance", "croissance", None, "growth", Neutral, B1),
        (
            "entreprise",
            "entreprise",
            None,
            "company / business",
            Neutral,
            B1,
        ),
        ("société", "société", None, "company / society", Neutral, B1),
        ("client", "client", None, "client / customer", Neutral, A2),
        ("budget", "budget", None, "budget", Neutral, B1),
        ("risque", "risque", None, "risk", Neutral, B1),
        ("hausse", "hausse", None, "rise / increase", Neutral, B1),
        ("baisse", "baisse", None, "drop / decline", Neutral, B1),
        ("prix", "prix", None, "price", Neutral, A1),
        ("valeur", "valeur", None, "value / security", Neutral, B1),
        (
            "portefeuille",
            "portefeuille",
            None,
            "portfolio / wallet",
            Neutral,
            B1,
        ),
        (
            "investisseur",
            "investisseur",
            None,
            "investor",
            Neutral,
            B1,
        ),
        ("secteur", "secteur", None, "sector", Neutral, B1),
        (
            "résultat",
            "résultat",
            None,
            "result / earnings",
            Neutral,
            B1,
        ),
        (
            "trimestre",
            "trimestre",
            None,
            "quarter (fiscal)",
            Neutral,
            B2,
        ),
        ("bénéfice", "bénéfice", None, "profit", Neutral, B1),
        ("revenu", "revenu", None, "income / revenue", Neutral, B1),
        ("dette", "dette", None, "debt", Neutral, B1),
        ("crédit", "crédit", None, "credit", Neutral, B1),
        ("hypothèque", "hypothèque", None, "mortgage", Neutral, B2),
        ("emploi", "emploi", None, "job / employment", Neutral, B1),
        ("chômage", "chômage", None, "unemployment", Neutral, B1),
        (
            "consommateur",
            "consommateur",
            None,
            "consumer",
            Neutral,
            B1,
        ),
        (
            "politique",
            "politique",
            None,
            "policy / politics",
            Neutral,
            B1,
        ),
        ("monétaire", "monétaire", None, "monetary", Neutral, B2),
        ("financier", "financier", None, "financial", Neutral, B1),
        (
            "boursier",
            "boursier",
            None,
            "stock-market (adj)",
            Neutral,
            B2,
        ),
        ("indice", "indice", None, "index", Neutral, B2),
        ("devise", "devise", None, "currency", Neutral, B2),
        (
            "dollar",
            "dollar",
            Some("piasse"),
            "dollar (QC: piasse)",
            Quebec,
            A2,
        ),
        ("semaine", "semaine", None, "week", Neutral, A1),
        ("année", "année", None, "year", Neutral, A1),
        ("mois", "mois", None, "month", Neutral, A1),
        ("jour", "jour", None, "day", Neutral, A1),
        ("temps", "temps", None, "time / weather", Neutral, A1),
        ("moment", "moment", None, "moment", Neutral, A1),
        (
            "monde",
            "monde",
            Some("le monde"),
            "world / people (QC)",
            Quebec,
            A2,
        ),
        ("gens", "gens", None, "people", Neutral, A2),
        ("travail", "travail", Some("job"), "work / job", Quebec, A1),
        ("argent", "argent", None, "money", Neutral, A1),
        ("maison", "maison", None, "house / home", Neutral, A1),
        ("ville", "ville", None, "city", Neutral, A1),
        ("pays", "pays", None, "country", Neutral, A1),
        (
            "gouvernement",
            "gouvernement",
            None,
            "government",
            Neutral,
            B1,
        ),
        (
            "question",
            "question",
            None,
            "question / issue",
            Neutral,
            A1,
        ),
        ("problème", "problème", None, "problem", Neutral, A1),
        ("solution", "solution", None, "solution", Neutral, A2),
        ("situation", "situation", None, "situation", Neutral, B1),
        ("tendance", "tendance", None, "trend", Neutral, B1),
        ("impact", "impact", None, "impact", Neutral, B1),
        ("niveau", "niveau", None, "level", Neutral, B1),
        ("chiffre", "chiffre", None, "figure / number", Neutral, B1),
        ("donnée", "donnée", None, "data point", Neutral, B1),
        ("nouvelle", "nouvelle", None, "news item", Neutral, A2),
        ("rapport", "rapport", None, "report / ratio", Neutral, B1),
        ("décision", "décision", None, "decision", Neutral, B1),
        ("raison", "raison", None, "reason", Neutral, A2),
        ("exemple", "exemple", None, "example", Neutral, A1),
        ("besoin", "besoin", None, "need", Neutral, A2),
        ("chance", "chance", None, "luck / chance", Neutral, A2),
        ("idée", "idée", None, "idea", Neutral, A1),
        ("effet", "effet", None, "effect", Neutral, B1),
        ("aujourd'hui", "aujourd'hui", None, "today", Neutral, A1),
        (
            "maintenant",
            "maintenant",
            Some("astheure"),
            "now (QC: astheure)",
            Quebec,
            A1,
        ),
        ("toujours", "toujours", None, "always / still", Neutral, A1),
        ("encore", "encore", None, "still / again", Neutral, A1),
        ("vraiment", "vraiment", None, "really", Neutral, A1),
        ("surtout", "surtout", None, "especially", Neutral, A2),
        ("cependant", "cependant", None, "however", Formal, B1),
        (
            "pourtant",
            "pourtant",
            None,
            "yet / nevertheless",
            Neutral,
            B1,
        ),
        ("malgré", "malgré", None, "despite", Neutral, B1),
        (
            "puisque",
            "puisque",
            None,
            "since / seeing that",
            Neutral,
            B1,
        ),
        (
            "bien",
            "bien",
            Some("ben"),
            "well / very (QC: ben)",
            Quebec,
            A1,
        ),
        (
            "puis",
            "puis",
            Some("pis"),
            "then / and (QC: pis)",
            Quebec,
            A2,
        ),
        (
            "ici",
            "ici",
            Some("icitte"),
            "here (QC: icitte)",
            Quebec,
            A1,
        ),
        (
            "bientôt",
            "bientôt",
            Some("tantôt"),
            "soon / later today (QC: tantôt)",
            Quebec,
            A2,
        ),
        ("beaucoup", "beaucoup", None, "a lot", Neutral, A1),
        ("assez", "assez", None, "enough / fairly", Neutral, A2),
        ("plutôt", "plutôt", None, "rather", Neutral, B1),
        ("environ", "environ", None, "approximately", Neutral, B1),
        ("davantage", "davantage", None, "more / further", Formal, B2),
        ("néanmoins", "néanmoins", None, "nonetheless", Formal, B2),
    ];

    raw.iter()
        .enumerate()
        .map(|(i, (fr, lemma, spoken, en, reg, band))| {
            word(i + 1, fr, lemma, *spoken, en, *reg, *band)
        })
        .collect()
}

fn seed_chunks() -> Vec<Item> {
    use CefrBand::*;
    use Register::*;
    let raw: &[SeedLexRow] = &[
        (
            "ça fait que",
            "ça fait que",
            Some("faque"),
            "so / therefore (QC)",
            Quebec,
            B1,
        ),
        (
            "avoir l'air de",
            "avoir l'air de",
            Some("avoir l'air"),
            "to seem / look like",
            Spoken,
            B1,
        ),
        (
            "être en train de",
            "être en train de",
            Some("en train de"),
            "to be in the middle of",
            Neutral,
            A2,
        ),
        (
            "tu sais",
            "tu sais",
            Some("t'sais"),
            "you know (filler)",
            Quebec,
            B1,
        ),
        (
            "il y a",
            "il y a",
            Some("y'a"),
            "there is / there are",
            Spoken,
            A1,
        ),
        (
            "pas du tout",
            "pas du tout",
            Some("pantoute"),
            "not at all (QC: pantoute)",
            Quebec,
            B1,
        ),
        (
            "tu sais-tu",
            "tu sais-tu",
            Some("sais-tu"),
            "do you know (QC -tu question)",
            Quebec,
            B1,
        ),
        (
            "en fait",
            "en fait",
            None,
            "actually / in fact",
            Neutral,
            A2,
        ),
        (
            "au fond",
            "au fond",
            None,
            "basically / deep down",
            Spoken,
            B1,
        ),
        (
            "par contre",
            "par contre",
            None,
            "on the other hand",
            Neutral,
            A2,
        ),
        (
            "quand même",
            "quand même",
            None,
            "still / all the same",
            Spoken,
            B1,
        ),
        (
            "tout de suite",
            "tout de suite",
            Some("toute suite"),
            "right away",
            Spoken,
            A2,
        ),
        (
            "ce n'est pas",
            "ce n'est pas",
            Some("c'est pas"),
            "it's not",
            Spoken,
            A1,
        ),
        (
            "il faut que",
            "il faut que",
            Some("faut que"),
            "it is necessary that (+ subj)",
            Spoken,
            B1,
        ),
        (
            "je ne sais pas",
            "je ne sais pas",
            Some("j'sais pas"),
            "I don't know",
            Spoken,
            A1,
        ),
        (
            "on dirait que",
            "on dirait que",
            None,
            "it looks like / seems like",
            Spoken,
            B1,
        ),
        ("ça dépend", "ça dépend", None, "it depends", Neutral, A2),
        (
            "pas mal",
            "pas mal",
            None,
            "quite a bit / pretty good",
            Quebec,
            B1,
        ),
        (
            "en tout cas",
            "en tout cas",
            Some("entéka"),
            "anyway / in any case (QC)",
            Quebec,
            B1,
        ),
        ("d'accord", "d'accord", None, "okay / agreed", Neutral, A1),
        ("du coup", "du coup", None, "so / as a result", Spoken, B1),
        ("à cause de", "à cause de", None, "because of", Neutral, A2),
        ("grâce à", "grâce à", None, "thanks to", Neutral, B1),
        (
            "par rapport à",
            "par rapport à",
            None,
            "compared to / regarding",
            Neutral,
            B1,
        ),
        (
            "au niveau de",
            "au niveau de",
            None,
            "in terms of / at the level of",
            Neutral,
            B1,
        ),
        (
            "en termes de",
            "en termes de",
            None,
            "in terms of",
            Neutral,
            B1,
        ),
        (
            "à long terme",
            "à long terme",
            None,
            "in the long run",
            Neutral,
            B1,
        ),
        (
            "à court terme",
            "à court terme",
            None,
            "in the short run",
            Neutral,
            B1,
        ),
        (
            "taux d'intérêt",
            "taux d'intérêt",
            None,
            "interest rate",
            Neutral,
            B1,
        ),
        (
            "banque centrale",
            "banque centrale",
            None,
            "central bank",
            Neutral,
            B1,
        ),
        (
            "marché boursier",
            "marché boursier",
            None,
            "stock market",
            Neutral,
            B1,
        ),
        (
            "point de vue",
            "point de vue",
            None,
            "point of view",
            Neutral,
            B1,
        ),
        (
            "faire face à",
            "faire face à",
            None,
            "to face / cope with",
            Neutral,
            B1,
        ),
        (
            "mettre en place",
            "mettre en place",
            None,
            "to put in place / set up",
            Neutral,
            B1,
        ),
        (
            "tenir compte de",
            "tenir compte de",
            None,
            "to take into account",
            Neutral,
            B2,
        ),
        (
            "se rendre compte",
            "se rendre compte",
            None,
            "to realize",
            Neutral,
            B1,
        ),
        (
            "avoir besoin de",
            "avoir besoin de",
            None,
            "to need",
            Neutral,
            A2,
        ),
        (
            "avoir envie de",
            "avoir envie de",
            None,
            "to feel like",
            Neutral,
            A2,
        ),
        (
            "venir de",
            "venir de",
            None,
            "to have just done",
            Neutral,
            A2,
        ),
        (
            "être censé",
            "être censé",
            None,
            "to be supposed to",
            Neutral,
            B1,
        ),
        (
            "être prêt à",
            "être prêt à",
            None,
            "to be ready to",
            Neutral,
            A2,
        ),
        (
            "n'importe quoi",
            "n'importe quoi",
            None,
            "anything / nonsense",
            Spoken,
            B1,
        ),
        (
            "peu importe",
            "peu importe",
            None,
            "no matter / regardless",
            Neutral,
            B1,
        ),
        (
            "tout à fait",
            "tout à fait",
            None,
            "absolutely / completely",
            Neutral,
            B1,
        ),
        (
            "de plus en plus",
            "de plus en plus",
            None,
            "more and more",
            Neutral,
            A2,
        ),
        (
            "de moins en moins",
            "de moins en moins",
            None,
            "less and less",
            Neutral,
            B1,
        ),
        (
            "en même temps",
            "en même temps",
            None,
            "at the same time",
            Neutral,
            A2,
        ),
        (
            "tout à l'heure",
            "tout à l'heure",
            Some("tantôt"),
            "earlier / in a little while",
            Spoken,
            A2,
        ),
        (
            "c'est-à-dire",
            "c'est-à-dire",
            None,
            "that is to say",
            Neutral,
            B1,
        ),
        ("autour de", "autour de", None, "around", Neutral, A2),
        (
            "au cours de",
            "au cours de",
            None,
            "during / over the course of",
            Formal,
            B1,
        ),
        (
            "malgré tout",
            "malgré tout",
            None,
            "in spite of everything",
            Neutral,
            B1,
        ),
        (
            "bien sûr",
            "bien sûr",
            Some("ben sûr"),
            "of course",
            Spoken,
            A1,
        ),
        (
            "ça vaut la peine",
            "ça vaut la peine",
            None,
            "it's worth it",
            Neutral,
            B1,
        ),
        (
            "tant mieux",
            "tant mieux",
            None,
            "so much the better",
            Spoken,
            B1,
        ),
    ];

    raw.iter()
        .enumerate()
        .map(|(i, (fr, lemma, spoken, en, reg, band))| {
            chunk(i + 1, fr, lemma, *spoken, en, *reg, *band)
        })
        .collect()
}

fn seed_grammar() -> Vec<Item> {
    use CefrBand::*;
    use Register::*;
    let raw: &[SeedGrammarRow] = &[
        (
            "Articles définis et indéfinis (le/la/les, un/une/des)",
            "le la les",
            None,
            "Definite and indefinite articles with noun gender",
            Neutral,
            A1,
            "a1_articles_gender",
        ),
        (
            "Articles partitifs (du/de la/de l'/des)",
            "du de la",
            None,
            "Partitive articles for uncountable quantities",
            Neutral,
            A1,
            "a1_articles_gender",
        ),
        (
            "Accord des adjectifs (genre et nombre)",
            "accord adjectif",
            None,
            "Adjective agreement in gender and number",
            Neutral,
            A1,
            "a1_articles_gender",
        ),
        (
            "Présent des verbes en -er, -ir, -re",
            "présent régulier",
            None,
            "Regular present tense conjugation",
            Neutral,
            A1,
            "a1_present_core",
        ),
        (
            "Présent des verbes irréguliers essentiels (être/avoir/aller/faire)",
            "présent irrégulier",
            None,
            "Core irregular present verbs",
            Neutral,
            A1,
            "a1_present_core",
        ),
        (
            "Verbes pronominaux au présent",
            "se",
            None,
            "Reflexive verbs in present tense",
            Neutral,
            A1,
            "a1_present_core",
        ),
        (
            "Négation de base (ne ... pas)",
            "ne pas",
            Some("pas"),
            "Basic negation (spoken drops ne)",
            Spoken,
            A1,
            "a1_negation_questions",
        ),
        (
            "Questions avec est-ce que et intonation",
            "est-ce que",
            Some("tu"),
            "Yes/no questions (formal vs spoken/QC -tu)",
            Spoken,
            A1,
            "a1_negation_questions",
        ),
        (
            "Futur proche (aller + infinitif)",
            "aller infinitif",
            None,
            "Near future construction",
            Neutral,
            A1,
            "a2_future_proche_simple",
        ),
        (
            "Passé composé avec avoir",
            "avoir participe",
            None,
            "Passé composé with auxiliary avoir",
            Neutral,
            A2,
            "a2_passe_compose",
        ),
        (
            "Passé composé avec être (DR MRS VANDERTRAMP + pronominaux)",
            "être participe",
            None,
            "Passé composé with auxiliary être and agreement",
            Neutral,
            A2,
            "a2_passe_compose",
        ),
        (
            "Passé récent (venir de + infinitif)",
            "venir de",
            None,
            "Recent past with venir de",
            Neutral,
            A2,
            "a2_passe_compose",
        ),
        (
            "Formation et emplois de l'imparfait",
            "imparfait",
            None,
            "Imparfait formation and background descriptions",
            Neutral,
            A2,
            "a2_imparfait",
        ),
        (
            "Pronoms COD (le/la/les) avant le verbe",
            "le la les",
            None,
            "Direct object pronoun placement",
            Neutral,
            A2,
            "a2_pronouns_cod_coi",
        ),
        (
            "Pronoms COI (lui/leur)",
            "lui leur",
            None,
            "Indirect object pronouns lui/leur",
            Neutral,
            A2,
            "a2_pronouns_cod_coi",
        ),
        (
            "Comparatif et superlatif (plus/moins/aussi ... que)",
            "plus que",
            None,
            "Comparatives and superlatives",
            Neutral,
            A2,
            "a2_future_proche_simple",
        ),
        (
            "Futur simple",
            "futur simple",
            None,
            "Simple future tense",
            Neutral,
            A2,
            "a2_future_proche_simple",
        ),
        (
            "Négations avancées (ne ... plus / jamais / rien / personne)",
            "ne plus",
            Some("plus jamais"),
            "Extended negation structures",
            Neutral,
            A2,
            "a1_negation_questions",
        ),
        (
            "Prépositions de lieu (à/en/au/aux/chez)",
            "au en chez",
            None,
            "Prepositions of place for cities and countries",
            Neutral,
            A2,
            "a2_imparfait",
        ),
        (
            "Contraste imparfait vs passé composé",
            "imparfait passé composé",
            None,
            "Narrative contrast between ongoing state and completed event",
            Neutral,
            B1,
            "b1_imparfait_vs_pc",
        ),
        (
            "Pronom y (lieux et à + chose)",
            "y",
            None,
            "Pronoun y replacing à + noun or place",
            Neutral,
            B1,
            "b1_pronouns_y_en",
        ),
        (
            "Pronom en (quantités et de + chose)",
            "en",
            None,
            "Pronoun en replacing de + noun or quantity",
            Neutral,
            B1,
            "b1_pronouns_y_en",
        ),
        (
            "Double pronoms (me le, le lui, y en)",
            "le lui",
            None,
            "Double object pronoun ordering",
            Neutral,
            B1,
            "b1_pronouns_y_en",
        ),
        (
            "Pronoms relatifs simples (qui / que / où)",
            "qui que où",
            None,
            "Simple relative pronouns",
            Neutral,
            B1,
            "b1_relative_pronouns",
        ),
        (
            "Pronom relatif dont",
            "dont",
            None,
            "Relative pronoun dont (for de + noun)",
            Neutral,
            B1,
            "b1_relative_pronouns",
        ),
        (
            "Conditionnel présent (politesse et hypothèse)",
            "conditionnel présent",
            None,
            "Present conditional for politeness and hypotheses",
            Neutral,
            B1,
            "b1_conditional",
        ),
        (
            "Hypothèses avec si (si + présent / si + imparfait)",
            "si",
            None,
            "Real and unreal conditional clauses with si",
            Neutral,
            B1,
            "b1_conditional",
        ),
        (
            "Subjonctif présent — nécessité et volonté (il faut que, vouloir que)",
            "il faut que",
            Some("faut que"),
            "Subjunctive after necessity and volition triggers",
            Neutral,
            B1,
            "b1_subjunctive_core",
        ),
        (
            "Subjonctif présent — émotion et doute (bien que, pour que)",
            "bien que",
            None,
            "Subjunctive after conjunctions and emotion/doubt",
            Neutral,
            B1,
            "b1_subjunctive_core",
        ),
        (
            "Accord du participe passé avec COD antéposé",
            "accord participe passé",
            None,
            "Past participle agreement with preceding direct object",
            Formal,
            B2,
            "b2_passive_nominalization",
        ),
        (
            "Subjonctif vs indicatif (espérer, penser que, ne pas penser que)",
            "penser que",
            None,
            "Nuanced subjunctive vs indicative selection",
            Neutral,
            B2,
            "b2_subjunctive_nuance",
        ),
        (
            "Conditionnel passé et hypothèse irréelle (si + plus-que-parfait)",
            "conditionnel passé",
            None,
            "Past conditional for counterfactual regrets",
            Neutral,
            B2,
            "b1_conditional",
        ),
        (
            "Pronoms relatifs composés (lequel, auquel, duquel)",
            "lequel",
            None,
            "Compound relative pronouns after prepositions",
            Formal,
            B2,
            "b1_relative_pronouns",
        ),
        (
            "Voix passive et tournures impersonnelles / on",
            "voix passive",
            None,
            "Passive voice vs natural French 'on' alternatives",
            Neutral,
            B2,
            "b2_passive_nominalization",
        ),
        (
            "Syntaxe parlée québécoise (particule -tu, chute du ne, tu -> t', il -> y)",
            "tu sais-tu",
            Some("y'a / t'sais / faque"),
            "Spoken fr-QC contractions, -tu interrogative, and elisions",
            Quebec,
            B2,
            "b2_spoken_quebec_syntax",
        ),
    ];

    raw.iter()
        .enumerate()
        .map(|(i, (fr, lemma, spoken, en, reg, band, cluster))| {
            grammar(i + 1, fr, lemma, *spoken, en, *reg, *band, cluster)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_payload_meets_curriculum_size_and_qc_variants() {
        let payload = build_seed_payload(DEFAULT_MARCHES_RSS.to_string());
        let words = payload
            .items
            .iter()
            .filter(|i| i.item_type == ItemType::Word)
            .count();
        let chunks = payload
            .items
            .iter()
            .filter(|i| i.item_type == ItemType::Chunk)
            .count();
        let grammars = payload
            .items
            .iter()
            .filter(|i| i.item_type == ItemType::Grammar)
            .count();

        assert!(words + chunks >= 200, "expected >= 200 words+chunks");
        assert!(grammars >= 35, "expected >= 35 grammar milestones");
        assert_eq!(payload.profile.target_dialect, "fr-QC");
        assert_eq!(payload.feeds.len(), 2);
        assert!(payload.feeds[0].enabled);
        assert!(!payload.feeds[1].enabled);
        assert!(payload
            .items
            .iter()
            .any(|i| i.spoken_form.as_deref() == Some("faque")));
        assert!(payload
            .items
            .iter()
            .any(|i| i.spoken_form.as_deref() == Some("pantoute")));
    }
}
