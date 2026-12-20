//! Rechka additions on top of the Handy pipeline: snippets, the spoken
//! "send" command and per-app writing styles.
//!
//! Everything here is pure text logic except [`frontmost_bundle_id`], so the
//! behavior is covered by unit tests on every platform.

use crate::settings::{Replacement, Snippet};
use once_cell::sync::Lazy;
use regex::Regex;

/// Lower-cases, folds `ё` into `е`, drops punctuation and collapses spaces, so
/// a spoken phrase compares equal however the recognizer punctuated it.
pub fn normalize_phrase(text: &str) -> String {
    let folded: String = text
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| if c == 'ё' { 'е' } else { c })
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The snippet whose trigger is the WHOLE dictated phrase. A trigger that is
/// only part of a sentence never fires, which keeps false expansions out.
pub fn match_snippet<'a>(text: &str, snippets: &'a [Snippet]) -> Option<&'a Snippet> {
    let spoken = normalize_phrase(text);
    if spoken.is_empty() {
        return None;
    }
    snippets
        .iter()
        .find(|s| !s.text.is_empty() && normalize_phrase(&s.trigger) == spoken)
}

static LOCAL_SPELLINGS: Lazy<Vec<(Regex, &str)>> =
    Lazy::new(|| {
        [
        (r"(?i)\bии\b", "ИИ"),
        (
            r"(?i)\b(ком)(ит)(а|у|е|ом|ы|ов|ам|ами|ах)?\b",
            "${1}м${2}${3}",
        ),
        (r"(?i)\b(к)амид([ \t,]+пуш)\b", "${1}оммит${2}"),
        (
            r"(?i)\b(д)[еи]пл[ео](й|я|ю|е|ем|и|ев|ям|ями|ях)\b",
            "${1}епло${2}",
        ),
        (r"(?i)\b(служители[ \t,]+(?:и[ \t]+)?)пастеры\b", "${1}пасторы"),
        (r"\bРавнюй([ \t]+результат[ \t]+с)\b", "Сравни$1"),
        // Parakeet can drop «и» and «в» and insert commas before the branch name.
        (
            r"(?i)\b(коммит)[ \t]*[-–—][ \t]*(пуш),[ \t]+ветку,[ \t]+([\p{L}\d][\p{L}\d_./-]*)\b",
            "${1} и ${2} в ветку ${3}",
        ),
    ]
    .into_iter()
    .map(|(pattern, replacement)| {
        (
            Regex::new(pattern).expect("valid spelling pattern"),
            replacement,
        )
    })
    .collect()
    });

pub fn apply_local_spellings(text: &str) -> String {
    let mut out = text.to_string();
    for (pattern, replacement) in LOCAL_SPELLINGS.iter() {
        if pattern.is_match(&out) {
            out = pattern.replace_all(&out, *replacement).into_owned();
        }
    }
    out
}

/// Russian case endings a brand name picks up in speech ("в Гугле", "Гугла").
const NOUN_ENDINGS: &str = "(?:а|у|ом|е|ы|ов|ам|ами|ах|ой|ю|я|ем)?";

/// Brand and product names the recognizer writes in Cyrillic, with the Latin
/// spelling to restore. Each pattern is the Cyrillic stem; `+` marks that it
/// declines (takes [`NOUN_ENDINGS`]). Order matters: longer names first.
/// Ambiguous everyday words (кодекс, курсор, питон, хром, мак) are left out.
const LATIN_TERMS: &[(&str, &str)] = &[
    (r"кетхаб", "GitHub"),
    (r"чаджи[ \t]+пити", "ChatGPT"),
    (r"апи|эй[ \t-]*пи[ \t-]*ай", "API"),
    (r"эм[ \t-]*си[ \t-]*пи|мси?пи", "MCP"),
    (r"джи[ \t-]*эл[ \t-]*эм|джилм", "GLM"),
    (
        r"(?:z|з|зи|зед|зэт|зет)[ \t]+(?:точка|dot)[ \t]+(?:эй[ \t]+ай|ai|аи|эй|ай)",
        "z.ai",
    ),
    (r"за[ \t]+точка[ \t]+(?:аии|ай[ \t]+ии)", "z.ai"),
    (r"(?:гугл|google)\s?хром+", "Google Chrome"),
    (r"(?:гугл|google)\s?док(?:с|и|ах|ов)", "Google Docs"),
    (r"(?:гугл|google)\s?мит+", "Google Meet"),
    (r"(?:гугл|google)\s?(?:диск|драйв)+", "Google Drive"),
    (r"(?:джи|г)\s?ме[йи]л+", "Gmail"),
    (r"(?:и|е)[-\s]?ме[йи]л+", "email"),
    (r"(?:эпп?|апп?|app)\s?стор+", "App Store"),
    (r"(?:гит|гет)\s?(?:хаб|хап)+", "GitHub"),
    (r"(?:гит|git)[ \t]+(?:коммит|commit)", "git commit"),
    (r"(?:гит|git)[ \t]+(?:пуш|push)", "git push"),
    (r"гит\s?лаб+", "GitLab"),
    (r"сафари", "Safari"),
    (r"(?:эпп?л|эпол|apple)\s?м[еэ]йл+", "Apple Mail"),
    (r"(?:эпп?л|эпол)+", "Apple"),
    // Alone, "мейл" means an email address or letter, not the Mail app.
    (r"м[еэ]йл+", "email"),
    (r"гу(?:гл|гол)+", "Google"),
    (r"ют(?:у|ю)б+", "YouTube"),
    (r"телеграмм?+", "Telegram"),
    (r"(?:ва|во)(?:тс|ц)апп?+", "WhatsApp"),
    (r"зум+", "Zoom"),
    (r"сл[аэ]к+", "Slack"),
    (r"ноуш[е]?н+", "Notion"),
    (r"фигм(?:а|ы|е|у|ой)", "Figma"),
    (r"айфон+", "iPhone"),
    (r"айпад+", "iPad"),
    (r"макбук+", "MacBook"),
    (r"айклауд+", "iCloud"),
    (r"мак\s?ос", "macOS"),
    (r"виндо(?:в|у)с", "Windows"),
    (r"майкрософт+", "Microsoft"),
    (r"[эе]ксел(?:ь|е|я|ю|ем)", "Excel"),
    (r"ворд+", "Word"),
    (r"па(?:уэ|ве)р\s?поинт+", "PowerPoint"),
    (r"(?:чат|chat)[-\s]?(?:гпт|gpt|джи\s?пи\s?ти)", "ChatGPT"),
    (
        r"(?:оу?пен)[ \t]*(?:эй[ \t]*)?ай|опенаи|Open[ \t]+AI",
        "OpenAI",
    ),
    (r"(?:клод|claude)\s?опус+", "Claude Opus"),
    (r"(?:клод|claude)\s?сон(?:н)?ет+", "Claude Sonnet"),
    (r"(?:клод|claude)\s?хайку", "Claude Haiku"),
    (r"клод+", "Claude"),
    (r"фейбл+", "Fable"),
    (r"(?:эн|н)\s?види(?:а|я|и|ю|ей|ии|ией|ию)?", "Nvidia"),
    (r"джемини", "Gemini"),
    (r"дип\s?сик+", "DeepSeek"),
    (r"перплексити", "Perplexity"),
    (r"мид\s?джорни", "Midjourney"),
    (r"копайлот+", "Copilot"),
    (r"грок+", "Grok"),
    (r"хаггинг\s?фейс+", "Hugging Face"),
    (r"интел+", "Intel"),
    (r"эй\s?эм\s?ди", "AMD"),
    (r"самсунг+", "Samsung"),
    (r"сяоми", "Xiaomi"),
    (r"хуав[еэ]й", "Huawei"),
    (r"нетфликс+", "Netflix"),
    (r"амазон+", "Amazon"),
    (r"эйр\s?подс", "AirPods"),
    (r"линкедин+", "LinkedIn"),
    (r"твиттер+", "Twitter"),
    (r"клауд\s?флер+", "Cloudflare"),
    (r"постгрес+", "Postgres"),
    (r"кубернетес+", "Kubernetes"),
    (r"убунту", "Ubuntu"),
    (r"антропик+", "Anthropic"),
    (r"докер+", "Docker"),
    (r"джава\s?скрипт+", "JavaScript"),
    (r"тайп\s?скрипт+", "TypeScript"),
    (r"пайтон+", "Python"),
    (r"линукс+", "Linux"),
    (r"инстаграм+", "Instagram"),
    (r"фейсбук+", "Facebook"),
    (r"тик\s?ток+", "TikTok"),
    (r"спотифай", "Spotify"),
    (r"дискорд+", "Discord"),
    (r"джир(?:а|ы|е|у|ой)", "Jira"),
    (r"трелло", "Trello"),
    (r"дропбокс+", "Dropbox"),
    (r"вай[-\s]?фай", "Wi-Fi"),
    (r"блюту(?:с|з)", "Bluetooth"),
];

static LATIN_TERM_PATTERNS: Lazy<Vec<(Regex, &'static str)>> = Lazy::new(|| {
    LATIN_TERMS
        .iter()
        .map(|(pattern, latin)| {
            let body = match pattern.strip_suffix('+') {
                Some(stem) => format!("(?:{stem}){NOUN_ENDINGS}"),
                None => format!("(?:{pattern})"),
            };
            let regex = Regex::new(&format!(r"(?i)\b{body}\b")).expect("valid brand pattern");
            (regex, *latin)
        })
        .collect()
});

// Model names also occur as everyday Russian words. Limit their conversion to
// model/product context, recognizable lists of names, and isolated dictation.
static AI_NAME: &str = r"(?:астр[ауые]|astra|код[еэ]кс(?:а|е|у|ом)?|codex|лун[аыеу]|luna)";
static AI_NAME_CONTEXT: Lazy<Regex> = Lazy::new(|| {
    let names = format!(r"{AI_NAME}(?:(?:[ \t]*,[ \t]*|[ \t]+){AI_NAME})*");
    let context =
        r"(?:модел(?:ь|и|ей|ью|ям|ями|ях)|model(?:s)?|OpenAI|ChatGPT|GPT(?:[- \t]*\d+(?:\.\d+)*)?)";
    Regex::new(&format!(
        r"(?i)(?:\b{context}[ \t]+(?:{names}|astro)\b|\b{names}[ \t]+(?:от[ \t]+|это[ \t]+)?{context}\b|\b(?:астра|astra)[ \t,]+(?:код[еэ]кс|codex)(?:[ \t,]+{AI_NAME})*\b|^\s*{AI_NAME}[.!?]?\s*$)"
    ))
    .expect("valid AI name context")
});
static AI_NAME_WORD: Lazy<Regex> =
    Lazy::new(|| Regex::new(&format!(r"(?i)\b(?:{AI_NAME}|astro)\b")).expect("valid AI name"));

// Keep ambiguous words unchanged outside a narrow technical context.
static TECH_CONTEXT: Lazy<Vec<(Regex, &str)>> = Lazy::new(|| {
    [
    (r"(?i)\b((?:GitHub|GitLab|git|коммит|ветк[аеуи])\b[^.!?\n]{0,60}?\b)full request\b","${1}pull request"),
    (r"(?i)\b((?:запусти|подключи)[ \t]+(?:приложение[ \t]+)?)кодекс\b","${1}Codex"),
    (r"(?i)\b((?:подключи|проверь|запусти)[ \t,]+(?:пожалуйста[ \t,]+)?)мсфей\b","${1}MCP"),
    (r"(?i)\b((?:зарегистрировал(?:ся|ась)|регистрация)[ \t]+в[ \t]+)(?:сертапе|сирпай|серб эй,[ \t]+в[ \t]+серб пиай)\b([.!?, \t]+(?:проверь[ \t]+)?(?:ключ|api)\b)","${1}SerpAPI$2"),
]
    .into_iter()
    .map(|(pattern, value)| (Regex::new(pattern).unwrap(),value))
    .collect()
});

static GITHUB_CODEX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(?:GitHub|тхаб)([ \t]+(?:и|and)[ \t]+)(?:код[еэ]кс|codex)\b")
        .expect("valid GitHub and Codex phrase")
});

static RECHKA_NAME: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(программ[аыеу]|приложени[еяю]|(?:не[ \t]+)?(?:распознала|расшифровала|поняла))[ \t]+речка\b")
        .expect("valid Rechka name")
});

/// Writes known brand and product names in Latin script: "в Гугле" -> "в Google".
pub fn apply_latin_terms(text: &str) -> String {
    let mut out = text.to_string();
    for (regex, latin) in LATIN_TERM_PATTERNS.iter() {
        if regex.is_match(&out) {
            out = regex.replace_all(&out, *latin).into_owned();
        }
    }
    for (pattern, replacement) in TECH_CONTEXT.iter() {
        if pattern.is_match(&out) {
            out = pattern.replace_all(&out, *replacement).into_owned();
        }
    }
    let paired_names = GITHUB_CODEX.replace_all(&out, "GitHub${1}Codex");
    let names_fixed = AI_NAME_CONTEXT.replace_all(&paired_names, |context: &regex::Captures| {
        AI_NAME_WORD
            .replace_all(&context[0], |name: &regex::Captures| {
                let lower = name[0].to_lowercase();
                if lower.starts_with("астр") || matches!(lower.as_str(), "astra" | "astro") {
                    "Astra"
                } else if lower.starts_with("лун") || lower == "luna" {
                    "Luna"
                } else {
                    "Codex"
                }
            })
            .into_owned()
    });
    RECHKA_NAME
        .replace_all(&names_fixed, "${1} «Речка»")
        .into_owned()
}

/// Place names the recognizer writes in lower case or declines where the
/// name is used in its fixed form ("филиал Тушину" -> "филиал Тушино").
/// Each entry: pattern -> fixed spelling. Forms that are both correct and a
/// common surname ("Тушина") are left alone.
const PLACE_NAMES: &[(&str, &str)] = &[
    (r"путилков(?:о|а|у|ом|е)", "Путилково"),
    (r"тушин(?:о|у|ом)", "Тушино"),
    (r"химки", "Химки"),
    (r"химках", "Химках"),
    (r"химок", "Химок"),
    (r"химкам", "Химкам"),
    (r"химками", "Химками"),
];

static PLACE_NAME_PATTERNS: Lazy<Vec<(Regex, &'static str)>> = Lazy::new(|| {
    PLACE_NAMES
        .iter()
        .map(|(pattern, fixed)| {
            let regex =
                Regex::new(&format!(r"(?i)\b(?:{pattern})\b")).expect("valid place pattern");
            (regex, *fixed)
        })
        .collect()
});

/// "филиал Тушина" / "финал Путилково" / "филиал тушено": next to the word
/// "филиал" (or its common mishearing "финал") a near-miss is the place name.
/// Outside this context "Тушина" (surname) and "тушено" (stewed) stay as is.
static BRANCH_CONTEXT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(финал|филиал)(а|е|ы|ов|ом)?(\s+)(путилков\w*|тушин\w*|тушен\w*|химк\w*)\b")
        .expect("valid branch pattern")
});

fn fix_branch_context(text: &str) -> String {
    BRANCH_CONTEXT
        .replace_all(text, |caps: &regex::Captures| {
            let word = &caps[1];
            let branch = if word.starts_with(|c: char| c.is_uppercase()) {
                "Филиал"
            } else {
                "филиал"
            };
            let ending = caps.get(2).map_or("", |m| m.as_str());
            let place = caps[4].to_lowercase();
            let fixed = if place.starts_with("путилков") {
                "Путилково".to_string()
            } else if place.starts_with("тушин") || place.starts_with("тушен") {
                "Тушино".to_string()
            } else {
                let mut chars = place.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().chain(chars).collect(),
                    None => String::new(),
                }
            };
            format!("{branch}{ending}{}{fixed}", &caps[3])
        })
        .into_owned()
}

/// Fixes spelling and capitalization of known place names.
pub fn apply_place_names(text: &str) -> String {
    let mut out = fix_branch_context(text);
    for (regex, fixed) in PLACE_NAME_PATTERNS.iter() {
        if regex.is_match(&out) {
            out = regex.replace_all(&out, *fixed).into_owned();
        }
    }
    out
}

const RUSSIAN_SMALL: &[&str] = &[
    "ноль|нуль",
    "один|одна",
    "два|две",
    "три",
    "четыре",
    "пять",
    "шесть",
    "семь",
    "восемь",
    "девять",
    "десять",
    "одиннадцать",
    "двенадцать",
    "тринадцать",
    "четырнадцать",
    "пятнадцать",
    "шестнадцать",
    "семнадцать",
    "восемнадцать",
    "девятнадцать",
];
const ENGLISH_SMALL: &[&str] = &[
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const RUSSIAN_TENS: &[&str] = &[
    "двадцать",
    "тридцать",
    "сорок",
    "пятьдесят",
    "шестьдесят",
    "семьдесят",
    "восемьдесят",
    "девяносто",
];
const ENGLISH_TENS: &[&str] = &[
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

fn number_pattern(small: &[&str], tens: &[&str], separator: &str) -> String {
    format!(
        "(?:{})(?:{separator}(?:{}))?|{}",
        tens.join("|"),
        small[1..10].join("|"),
        small.join("|")
    )
}

const RUSSIAN_HUNDREDS: &[&str] = &[
    "сто",
    "двести",
    "триста",
    "четыреста",
    "пятьсот",
    "шестьсот",
    "семьсот",
    "восемьсот",
    "девятьсот",
];

static NUMBER_WORD_PATTERN: Lazy<String> = Lazy::new(|| {
    let ru = number_pattern(RUSSIAN_SMALL, RUSSIAN_TENS, r"[ \t]+");
    let en = number_pattern(ENGLISH_SMALL, ENGLISH_TENS, r"(?:[ \t]+|-)");
    let russian_hundreds = RUSSIAN_HUNDREDS.join("|");
    let english_units = ENGLISH_SMALL[1..10].join("|");
    format!(
        r"(?:(?:{russian_hundreds})(?:[ \t]+(?:{ru}))?|(?:{english_units})[ \t]+hundred(?:[ \t]+(?:and[ \t]+)?(?:{en}))?|{ru}|{en})"
    )
});
static SPOKEN_DOT: Lazy<Regex> = Lazy::new(|| {
    let num = format!(r"(\d+|{})", *NUMBER_WORD_PATTERN);
    Regex::new(&format!(
        r"(?i)\b{num}[ \t]+(?:точка|point|dot)[ \t]+{num}\b"
    ))
    .expect("valid spoken dot")
});
static SPOKEN_INTEGER: Lazy<Regex> = Lazy::new(|| {
    let number = &*NUMBER_WORD_PATTERN;
    let scale = r"(?:тысяч\w*|миллион\w*|миллиард\w*|триллион\w*|thousand\w*|million\w*|billion\w*|trillion\w*)";
    // Keep larger phrases together, so «две тысячи пять» never becomes «2 тысячи 5».
    Regex::new(&format!(
        r"(?i)\b(?:(?:{number}[ \t]+)?{scale}\b(?:[ \t]+(?:{number}|{scale}|and)\b)*|({number})\b)"
    ))
    .expect("valid spoken integer")
});

static NUMBER_BEFORE_LIST_SEPARATOR: Lazy<Regex> = Lazy::new(|| {
    let number = &*NUMBER_WORD_PATTERN;
    Regex::new(&format!(r"(?i)\b(?:\d+|{number})[ \t]*[,;][ \t]*$"))
        .expect("valid preceding number in a list")
});
static NUMBER_AFTER_LIST_SEPARATOR: Lazy<Regex> = Lazy::new(|| {
    let number = &*NUMBER_WORD_PATTERN;
    Regex::new(&format!(
        r"(?i)^[ \t]*[,;][ \t]*(?:\d+|{number})[ \t]*(?:[,;.!?\r\n)\]]|$)"
    ))
    .expect("valid following number in a list")
});
static COUNT_OCCURRENCES: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^[ \t]+раз\b").expect("valid occurrence count"));

fn one_has_numeric_context(word: &str, before: &str, after: &str) -> bool {
    let next = after.trim_start_matches([' ', '\t']);
    let ends_list_item =
        next.is_empty() || next.starts_with([',', ';', '.', '!', '?', '\r', '\n', ')', ']']);

    NUMBER_AFTER_LIST_SEPARATOR.is_match(after)
        || (ends_list_item && NUMBER_BEFORE_LIST_SEPARATOR.is_match(before))
        || (word.to_lowercase() == "один" && COUNT_OCCURRENCES.is_match(after))
        || before.split_whitespace().next_back().is_some_and(|word| {
            matches!(
                word.to_lowercase().as_str(),
                "номер" | "версия" | "код" | "number" | "version" | "code"
            )
        })
}

fn word_value(word: &str) -> Option<u16> {
    for words in [RUSSIAN_SMALL, ENGLISH_SMALL] {
        if let Some(index) = words
            .iter()
            .position(|variants| variants.split('|').any(|w| w == word))
        {
            return Some(index as u16);
        }
    }
    for tens in [RUSSIAN_TENS, ENGLISH_TENS] {
        if let Some(index) = tens.iter().position(|w| *w == word) {
            return Some((index as u16 + 2) * 10);
        }
    }
    RUSSIAN_HUNDREDS
        .iter()
        .position(|w| *w == word)
        .map(|index| (index as u16 + 1) * 100)
}

fn number_value(token: &str) -> String {
    if token.starts_with(|c: char| c.is_numeric()) {
        return token.to_string();
    }
    let lower = token.to_lowercase();
    let mut value = 0;
    for word in lower.split(|c: char| c.is_ascii_whitespace() || c == '-') {
        match word {
            "" | "and" => {}
            "hundred" => value *= 100,
            _ => match word_value(word) {
                Some(part) => value += part,
                None => return token.to_string(),
            },
        }
    }
    value.to_string()
}

/// Converts spoken version separators and cardinal numbers up to 999.
pub fn apply_spoken_numbers(text: &str) -> String {
    let mut out = text.to_string();
    // The following decimal can start at the final component of the preceding one.
    while SPOKEN_DOT.is_match(&out) {
        out = SPOKEN_DOT
            .replace_all(&out, |caps: &regex::Captures| {
                format!("{}.{}", number_value(&caps[1]), number_value(&caps[2]))
            })
            .into_owned();
    }
    SPOKEN_INTEGER
        .replace_all(&out, |caps: &regex::Captures| {
            let Some(matched) = caps.get(1) else {
                return caps[0].to_string();
            };
            let before = &out[..matched.start()];
            let after = &out[matched.end()..];
            let path_char = |c: char| matches!(c, '/' | '\\' | '@' | '_' | '#' | '=');
            let token_start = before.split_whitespace().next_back().unwrap_or("");
            if before.ends_with(path_char)
                || after.starts_with(path_char)
                || (!before.ends_with(char::is_whitespace) && token_start.contains(path_char))
                || (matched.as_str().to_lowercase() == "сорок"
                    && token_start.to_lowercase() == "стая")
            {
                return matched.as_str().to_owned();
            }
            let number = number_value(matched.as_str());
            // These words also act as indefinite pronouns in ordinary prose.
            if number == "1"
                && matched.as_str() != out.trim().trim_end_matches(['.', '!', '?'])
                && !one_has_numeric_context(
                    matched.as_str(),
                    &out[..matched.start()],
                    &out[matched.end()..],
                )
            {
                return matched.as_str().to_string();
            }
            number
        })
        .into_owned()
}

/// Shared by live dictation, history and the offline evaluation CLI.
pub fn format_local(text: &str, settings: &crate::settings::AppSettings) -> String {
    let mut final_text = apply_local_spellings(text);
    if settings.latin_terms_enabled {
        final_text = apply_latin_terms(&final_text);
    }
    final_text = apply_spoken_numbers(&final_text);
    final_text = apply_place_names(&final_text);
    apply_replacements(&final_text, &settings.replacements)
}

/// The user's own whole-word replacements, case-insensitive, applied in order.
pub fn apply_replacements(text: &str, replacements: &[Replacement]) -> String {
    let mut out = text.to_string();
    for r in replacements {
        let from = r.from.trim();
        if from.is_empty() {
            continue;
        }
        let words: Vec<String> = from.split_whitespace().map(regex::escape).collect();
        let pattern = format!(r"(?i)\b{}\b", words.join(r"\s+"));
        if let Ok(regex) = Regex::new(&pattern) {
            out = regex.replace_all(&out, regex::NoExpand(&r.to)).into_owned();
        }
    }
    out
}

/// Spoken endings that mean "submit after pasting".
const SEND_ENDINGS: &[&[&str]] = &[
    &["send", "it"],
    &["отправить"],
    &["отправь"],
    &["отправляй"],
];

/// Removes a trailing spoken send command. Returns the text to paste (possibly
/// empty when the whole phrase was the command) and whether to submit.
/// A word right before the ending that makes it part of the sentence, not a
/// command: "надо отправить", "не отправляй", "I will send it".
const SEND_BLOCKERS: &[&str] = &[
    "не",
    "ни",
    "надо",
    "нужно",
    "нужна",
    "нужен",
    "можно",
    "нельзя",
    "пора",
    "стоит",
    "чтобы",
    "чтоб",
    "хочу",
    "хочешь",
    "хотел",
    "хотела",
    "хотим",
    "хотите",
    "могу",
    "может",
    "можешь",
    "можете",
    "сможешь",
    "сможете",
    "смогу",
    "буду",
    "будем",
    "будешь",
    "будет",
    "будут",
    "забыл",
    "забыла",
    "забыли",
    "успеть",
    "успел",
    "успела",
    "решил",
    "решила",
    "должен",
    "должна",
    "должны",
    "просил",
    "просила",
    "просили",
    "попробуй",
    "попробую",
    "собираюсь",
    "пришлось",
    "как",
    "что",
    "куда",
    "кому",
    "когда",
    "зачем",
    "почему",
    "где",
    "ли",
    "бы",
    "to",
    "will",
    "can",
    "cant",
    "can't",
    "could",
    "should",
    "must",
    "would",
    "not",
    "dont",
    "don't",
    "didnt",
    "didn't",
    "never",
    "ill",
    "i'll",
    "well",
    "we'll",
    "gonna",
    "wanna",
];

pub fn strip_send_command(text: &str) -> (String, bool) {
    let words: Vec<&str> = text.split_whitespace().collect();
    for ending in SEND_ENDINGS {
        if words.len() < ending.len() {
            continue;
        }
        if let Some(prev) = words.len().checked_sub(ending.len() + 1).map(|i| words[i]) {
            // "надо, отправить" with a pause mark is still a command.
            let pause = prev.ends_with(|c: char| ",.;:!?—-".contains(c));
            let prev_word = prev
                .trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
                .to_lowercase();
            if !pause && SEND_BLOCKERS.contains(&prev_word.as_str()) {
                continue;
            }
        }
        let tail = &words[words.len() - ending.len()..];
        let matches = tail
            .iter()
            .zip(ending.iter())
            .all(|(spoken, expected)| normalize_phrase(spoken) == *expected);
        if matches {
            let kept = words[..words.len() - ending.len()].join(" ");
            let kept = kept
                .trim_end_matches(|c: char| {
                    c == ',' || c == ';' || c == ':' || c == '-' || c == '—' || c.is_whitespace()
                })
                .to_string();
            return (kept, true);
        }
    }
    (text.to_string(), false)
}

/// Where the text is going, decided from the frontmost app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppStyle {
    /// Messengers: short, conversational, no final period.
    Chat,
    /// Mail clients: full sentences.
    Mail,
    /// Editors and terminals: identifiers as spoken, no final period.
    Code,
}

impl AppStyle {
    /// The built-in post-processing prompt for this style.
    pub fn prompt_id(self) -> &'static str {
        match self {
            AppStyle::Chat => RECHKA_STYLE_CHAT_PROMPT_ID,
            AppStyle::Mail => RECHKA_STYLE_MAIL_PROMPT_ID,
            AppStyle::Code => RECHKA_STYLE_CODE_PROMPT_ID,
        }
    }
}

pub const RECHKA_STYLE_CHAT_PROMPT_ID: &str = "rechka_style_chat";
pub const RECHKA_STYLE_MAIL_PROMPT_ID: &str = "rechka_style_mail";
pub const RECHKA_STYLE_CODE_PROMPT_ID: &str = "rechka_style_code";

const CHAT_APPS: &[&str] = &[
    "ru.keepcoder.Telegram",
    "org.telegram.desktop",
    "com.tdesktop.Telegram",
    "com.tinyspeck.slackmacgap",
    "net.whatsapp.WhatsApp",
    "desktop.WhatsApp",
    "com.apple.MobileSMS",
    "com.hnc.Discord",
    "com.microsoft.teams2",
    "com.microsoft.teams",
    "ru.vk.messenger",
    "com.viber.osx",
];

const MAIL_APPS: &[&str] = &[
    "com.apple.mail",
    "com.microsoft.Outlook",
    "com.readdle.smartemail-Mac",
    "com.readdle.SparkDesktop",
    "com.mimestream.Mimestream",
];

const CODE_APPS: &[&str] = &[
    "com.todesktop.230313mzl4w4u92", // Cursor
    "com.microsoft.VSCode",
    "com.microsoft.VSCodeInsiders",
    "com.apple.Terminal",
    "com.googlecode.iterm2",
    "dev.warp.Warp-Stable",
    "dev.zed.Zed",
    "com.apple.dt.Xcode",
    "com.openai.codex",
    "com.exafunction.windsurf",
];

/// The style for an app's bundle identifier; `None` keeps the user's defaults.
pub fn style_for_bundle_id(bundle_id: &str) -> Option<AppStyle> {
    if CHAT_APPS.contains(&bundle_id) {
        Some(AppStyle::Chat)
    } else if MAIL_APPS.contains(&bundle_id) {
        Some(AppStyle::Mail)
    } else if CODE_APPS.contains(&bundle_id) || bundle_id.starts_with("com.jetbrains.") {
        Some(AppStyle::Code)
    } else {
        None
    }
}

/// Local, model-free formatting for a style, applied after any LLM pass.
pub fn apply_local_style(text: &str, style: Option<AppStyle>) -> String {
    match style {
        Some(AppStyle::Chat) | Some(AppStyle::Code) => {
            // A single line ending in one period loses it; "..." and
            // multi-line text stay as they are.
            if !text.contains('\n') && text.ends_with('.') && !text.ends_with("..") {
                text[..text.len() - 1].to_string()
            } else {
                text.to_string()
            }
        }
        _ => text.to_string(),
    }
}

/// Bundle identifier of the frontmost application (macOS only).
#[cfg(target_os = "macos")]
pub fn frontmost_bundle_id() -> Option<String> {
    use objc2_app_kit::NSWorkspace;
    let workspace = NSWorkspace::sharedWorkspace();
    let app = workspace.frontmostApplication()?;
    app.bundleIdentifier().map(|id| id.to_string())
}

#[cfg(not(target_os = "macos"))]
pub fn frontmost_bundle_id() -> Option<String> {
    None
}

/// The style for whatever app is in front right now.
pub fn current_app_style() -> Option<AppStyle> {
    frontmost_bundle_id().and_then(|id| style_for_bundle_id(&id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snip(trigger: &str, text: &str) -> Snippet {
        Snippet {
            trigger: trigger.to_string(),
            text: text.to_string(),
        }
    }

    #[test]
    fn normalize_ignores_case_punctuation_and_yo() {
        assert_eq!(normalize_phrase("  Моя ПОДПИСЬ!  "), "моя подпись");
        assert_eq!(normalize_phrase("Ещё, раз."), "еще раз");
    }

    #[test]
    fn snippet_fires_only_on_the_whole_phrase() {
        let snippets = vec![snip("мой адрес", "Москва, ул. Примерная, 1")];
        assert_eq!(
            match_snippet("Мой адрес.", &snippets).map(|s| s.text.as_str()),
            Some("Москва, ул. Примерная, 1")
        );
        assert!(match_snippet("пришли мой адрес", &snippets).is_none());
        assert!(match_snippet("", &snippets).is_none());
    }

    #[test]
    fn empty_snippet_text_never_fires() {
        let snippets = vec![snip("подпись", "")];
        assert!(match_snippet("подпись", &snippets).is_none());
    }

    #[test]
    fn send_command_is_stripped_from_the_end() {
        assert_eq!(
            strip_send_command("Буду через пять минут, отправить."),
            ("Буду через пять минут".to_string(), true)
        );
        assert_eq!(
            strip_send_command("See you tomorrow, send it"),
            ("See you tomorrow".to_string(), true)
        );
        assert_eq!(strip_send_command("Отправь"), (String::new(), true));
    }

    #[test]
    fn send_word_inside_the_phrase_is_kept() {
        assert_eq!(
            strip_send_command("Надо отправить письмо завтра"),
            ("Надо отправить письмо завтра".to_string(), false)
        );
        assert_eq!(
            strip_send_command("I will send it later"),
            ("I will send it later".to_string(), false)
        );
    }

    #[test]
    fn styles_follow_bundle_ids() {
        assert_eq!(
            style_for_bundle_id("ru.keepcoder.Telegram"),
            Some(AppStyle::Chat)
        );
        assert_eq!(style_for_bundle_id("com.apple.mail"), Some(AppStyle::Mail));
        assert_eq!(
            style_for_bundle_id("com.jetbrains.pycharm"),
            Some(AppStyle::Code)
        );
        assert_eq!(style_for_bundle_id("com.apple.Safari"), None);
    }

    #[test]
    fn chat_style_drops_a_single_final_period() {
        assert_eq!(
            apply_local_style("Привет, как дела.", Some(AppStyle::Chat)),
            "Привет, как дела"
        );
        assert_eq!(apply_local_style("Ну...", Some(AppStyle::Chat)), "Ну...");
        assert_eq!(
            apply_local_style("Строка.\nЕщё.", Some(AppStyle::Chat)),
            "Строка.\nЕщё."
        );
        assert_eq!(
            apply_local_style("Добрый день.", Some(AppStyle::Mail)),
            "Добрый день."
        );
        assert_eq!(apply_local_style("Добрый день.", None), "Добрый день.");
    }

    #[test]
    fn brand_names_are_written_in_latin() {
        assert_eq!(
            apply_latin_terms("Открой Сафари, зайди в Гетхап и проверь почту в Эпл Мэйл."),
            "Открой Safari, зайди в GitHub и проверь почту в Apple Mail."
        );
        assert_eq!(apply_latin_terms("Найди в Гугле"), "Найди в Google");
        assert_eq!(
            apply_latin_terms("акции Энвидиа и чипы Нвидии"),
            "акции Nvidia и чипы Nvidia"
        );
        assert_eq!(
            apply_latin_terms("модель Клод Опус и Фейбл"),
            "модель Claude Opus и Fable"
        );
        assert_eq!(
            apply_latin_terms("искусственный интеллект"),
            "искусственный интеллект"
        );
        assert_eq!(
            apply_spoken_numbers("модель Fable 5 точка 2"),
            "модель Fable 5.2"
        );
        assert_eq!(apply_spoken_numbers("версия пять точка два"), "версия 5.2");
        assert_eq!(
            apply_spoken_numbers("macOS 1 точка 2 точка 3"),
            "macOS 1.2.3"
        );
        assert_eq!(apply_spoken_numbers("version two point one"), "version 2.1");
        assert_eq!(
            apply_spoken_numbers("Точка сбора в пять"),
            "Точка сбора в 5"
        );
        assert_eq!(apply_latin_terms("пришли на мейл"), "пришли на email");
        assert_eq!(apply_latin_terms("в Эпл Мэйл"), "в Apple Mail");
        assert_eq!(
            apply_place_names("филиал Путилкова, филиал Тушину, филиал химки"),
            "филиал Путилково, филиал Тушино, филиал Химки"
        );
        assert_eq!(
            apply_place_names("Путилково тушино химки, в химках"),
            "Путилково Тушино Химки, в Химках"
        );
        assert_eq!(apply_place_names("Анна Тушина"), "Анна Тушина");
        assert_eq!(
            apply_place_names("Финал Путилково. Филиал Тушина филиал Химки. Правильно тушено."),
            "Филиал Путилково. Филиал Тушино филиал Химки. Правильно тушено."
        );
        assert_eq!(apply_place_names("в филиале тушено"), "в филиале Тушино");
        assert_eq!(apply_place_names("финал чемпионата"), "финал чемпионата");
        assert_eq!(
            apply_latin_terms("файл на Google Драйв, спроси в чат GPT"),
            "файл на Google Drive, спроси в ChatGPT"
        );
        assert_eq!(
            apply_latin_terms("Гугл драйве и Чат GPT"),
            "Google Drive и ChatGPT"
        );
        assert_eq!(
            apply_latin_terms("гугл докс и гугл мит"),
            "Google Docs и Google Meet"
        );
        assert_eq!(apply_latin_terms("напиши в телеграме"), "напиши в Telegram");
        assert_eq!(apply_latin_terms("пришли на имейл"), "пришли на email");
        assert_eq!(apply_latin_terms("таблица в экселе"), "таблица в Excel");
    }

    #[test]
    fn formats_number_words_in_russian_and_english() {
        for (spoken, expected) in [
            ("шесть точка один, семь точка три", "6.1, 7.3"),
            ("six point one, seven dot three", "6.1, 7.3"),
            (
                "Двадцать три заявки, сорок пять писем",
                "23 заявки, 45 писем",
            ),
            ("one hundred and twenty-three", "123"),
            ("сто двадцать три", "123"),
            (
                "Номер один. One of us saw 6.1.",
                "Номер 1. One of us saw 6.1.",
            ),
            ("две тысячи пять", "две тысячи пять"),
            ("one million two hundred", "one million two hundred"),
        ] {
            assert_eq!(apply_spoken_numbers(spoken), expected, "{spoken}");
        }
    }

    #[test]
    fn formats_one_in_a_numeric_list_or_occurrence_count() {
        for (spoken, expected) in [
            ("Один, два, три, четыре, пять, семь.", "1, 2, 3, 4, 5, 7."),
            ("Один, 2, 3.", "1, 2, 3."),
            ("Two, one, three.", "2, 1, 3."),
            ("Два, один.", "2, 1."),
            ("Один раз сто рублей.", "1 раз 100 рублей."),
            ("Мы были там один раз.", "Мы были там 1 раз."),
            ("Один из нас ушёл.", "Один из нас ушёл."),
            ("Их пять, один из них ушёл.", "Их 5, один из них ушёл."),
            ("One of us left.", "One of us left."),
        ] {
            assert_eq!(apply_spoken_numbers(spoken), expected, "{spoken}");
        }
    }

    #[test]
    fn normalizes_git_vocabulary_in_recorded_dictation() {
        for (spoken, expected) in [
            (
                "Сделай комит-пуш, ветку, диктовка, диплей пока не запускай. Версия 6.1. Проверь тхаб и кодекс.",
                "Сделай коммит и пуш в ветку диктовка, деплой пока не запускай. Версия 6.1. Проверь GitHub и Codex.",
            ),
            ("Камид пуш. Пуш, комит, пуш.", "Коммит пуш. Пуш, коммит, пуш."),
            ("Без комита и диплоя", "Без коммита и деплоя"),
            ("Гит комит, затем гит пуш", "git commit, затем git push"),
            ("Гетхаб и кодекс", "GitHub и Codex"),
            (
                "Гражданский кодекс. Камид обновил дисплей. GitHub и гражданский кодекс.",
                "Гражданский кодекс. Камид обновил дисплей. GitHub и гражданский кодекс.",
            ),
        ] {
            let corrected = apply_latin_terms(&apply_local_spellings(spoken));
            assert_eq!(corrected, expected, "{spoken}");
        }
    }

    #[test]
    fn normalizes_ai_terms_without_modifying_a_url() {
        for (spoken, expected) in [
            (
                "Речка Апи за точка Аии Мспи Джилм.",
                "Речка API z.ai MCP GLM.",
            ),
            (
                "Речка Апи за точка Ай Ии Мсипи Джилм.",
                "Речка API z.ai MCP GLM.",
            ),
            ("Задание за точкой А.", "Задание за точкой А."),
            (
                "Например, API z.ai. Термины Ии.",
                "Например, API z.ai. Термины ИИ.",
            ),
            (
                "Например, Апи з точка Эй. Термины ии.",
                "Например, API z.ai. Термины ИИ.",
            ),
            (
                "Эй-пи-ай зед точка эй ай, эм си пи, джи эл эм.",
                "API z.ai, MCP, GLM.",
            ),
            (
                "https://api.z.ai/api и api_key",
                "https://api.z.ai/api и api_key",
            ),
            ("Что не поняла речка?", "Что не поняла «Речка»?"),
            ("За домом течёт речка.", "За домом течёт речка."),
        ] {
            assert_eq!(apply_latin_terms(&apply_local_spellings(spoken)), expected);
        }
    }

    #[test]
    fn restores_english_model_names_in_dictation() {
        for (spoken, expected) in [
            (
                "шесть точка один, семь точка три Астра кодекс Луна модели.",
                "6.1, 7.3 Astra Codex Luna модели.",
            ),
            ("Луне это модель Опен Ай.", "Luna это модель OpenAI."),
            (
                "Проверь модель Astro версию 6.1. OpenAI Codex and Luna, version 7.3, 23 requests.",
                "Проверь модель Astra версию 6.1. OpenAI Codex and Luna, version 7.3, 23 requests.",
            ),
            ("Сайт на Astro.", "Сайт на Astro."),
            (
                "модель Луна, GPT-6 Астра и ChatGPT Кодекс",
                "модель Luna, GPT-6 Astra и ChatGPT Codex",
            ),
            (
                "Проверь диктовку программы речка.",
                "Проверь диктовку программы «Речка».",
            ),
            (
                "Гражданский кодекс. На небе луна, под окном астра.",
                "Гражданский кодекс. На небе луна, под окном астра.",
            ),
        ] {
            assert_eq!(
                apply_spoken_numbers(&apply_latin_terms(spoken)),
                expected,
                "{spoken}"
            );
        }
    }

    #[test]
    fn mixed_terms_and_ordinary_words() {
        for (input, wanted) in [
            ("Проверь Кетхаб и чаджи пити.", "Проверь GitHub и ChatGPT."),
            (
                "Открой GitHub и проверь последний full request.",
                "Открой GitHub и проверь последний pull request.",
            ),
            (
                "Я зарегистрировался в Сертапе. Проверь ключ.",
                "Я зарегистрировался в SerpAPI. Проверь ключ.",
            ),
            (
                "Запусти кодекс, подключи Мсфей.",
                "Запусти Codex, подключи MCP.",
            ),
            (
                "Клад. Проверь гражданский кодекс. Full request.",
                "Клад. Проверь гражданский кодекс. Full request.",
            ),
            ("Служители и пастеры", "Служители и пасторы"),
            (
                "Равнюй результат с этой фразой.",
                "Сравни результат с этой фразой.",
            ),
        ] {
            assert_eq!(apply_latin_terms(&apply_local_spellings(input)), wanted);
        }
        let safe = "https://example.com/two feature/one-two стая сорок";
        assert_eq!(apply_spoken_numbers(safe), safe);
    }

    #[test]
    fn ordinary_words_are_not_touched() {
        // A verb from a brand, everyday words that only look similar.
        assert_eq!(apply_latin_terms("надо погуглить"), "надо погуглить");
        assert_eq!(
            apply_latin_terms("Гражданский кодекс и курсор"),
            "Гражданский кодекс и курсор"
        );
        assert_eq!(apply_latin_terms("хромированный мак"), "хромированный мак");
        assert_eq!(apply_latin_terms("слаква"), "слаква");
    }

    #[test]
    fn user_replacements_match_whole_words() {
        let r = vec![
            Replacement {
                from: "краски детства".into(),
                to: "«Краски детства»".into(),
            },
            Replacement {
                from: "ри".into(),
                to: "RI".into(),
            },
        ];
        assert_eq!(
            apply_replacements("Садик Краски Детства, при этом ри", &r),
            "Садик «Краски детства», при этом RI"
        );
    }

    #[test]
    fn send_word_inside_a_sentence_is_not_a_command() {
        for text in [
            "Завтра надо отправить.",
            "Не отправляй",
            "Документы нужно отправить",
            "I will send it",
            "Чтобы отправить",
        ] {
            let (kept, send) = strip_send_command(text);
            assert!(!send, "{text}");
            assert_eq!(kept, text);
        }
        assert_eq!(
            strip_send_command("Буду через десять минут, отправить"),
            ("Буду через десять минут".to_string(), true)
        );
        assert_eq!(
            strip_send_command("Это всё что надо, отправить"),
            ("Это всё что надо".to_string(), true)
        );
    }
}
