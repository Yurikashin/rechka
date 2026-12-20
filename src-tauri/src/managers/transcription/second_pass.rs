//! Verify one ambiguous term against its own audio, locally, without
//! letting a second decoding rewrite the rest of the sentence.
use super::{EngineError, Transcript};
use crate::rechka::normalize_phrase;
use once_cell::sync::Lazy;
use regex::Regex;

static SUSPECT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"(?i)\b(?:full request|кодекс|клад|мсфей|кетхаб|чаджи пити|",
        r"сэр паппи|сертапе|сирпай|серб пиай)\b"
    ))
    .unwrap()
});
static CUE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"(?i)\b(?:проверь|запусти|открой|подключи|зарегистрировал(?:ся|ась)|",
        r"модель|github|api|git|openai|сервер|ключ)[,!.? \t]+(?:пожалуйста[,!.? \t]+|в[ \t]+)?$"
    ))
    .unwrap()
});

pub(super) fn check(
    result: &mut Transcript,
    pcm: &[f32],
    decode: impl FnOnce(Vec<f32>) -> Result<Transcript, EngineError>,
) -> Result<(), EngineError> {
    let Some(found) = SUSPECT.find_iter(&result.text).find(|m| {
        let prefix = &result.text[..m.start()];
        let suffix = &result.text[m.end()..];
        CUE.is_match(prefix)
            && !suffix.starts_with(['/', '@', '-'])
            && (m.as_str().to_lowercase() != "кодекс"
                || suffix.trim().is_empty()
                || suffix.starts_with(['.', ',', '!', '?']))
    }) else {
        return Ok(());
    };
    let prefix = &result.text[..found.start()];
    let expected = match found.as_str().to_lowercase().as_str() {
        "full request" => "pull request",
        "кодекс" => "Codex",
        "клад" => "Claude",
        "мсфей" => "MCP",
        "кетхаб" => "GitHub",
        "чаджи пити" => "ChatGPT",
        _ => "SerpAPI",
    };
    // Only use timestamps if the word rows line up with the actual text.
    let index = prefix.split_whitespace().count();
    let end = index + found.as_str().split_whitespace().count();
    let Some(words) = result.words.get(index..end) else {
        return Ok(());
    };
    let spoken = words
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    if normalize_phrase(&spoken) != normalize_phrase(found.as_str()) {
        return Ok(());
    }
    let start_ms = words[0].t0_ms;
    let end_ms = words[words.len() - 1].t1_ms;
    if start_ms < 0
        || end_ms <= start_ms
        || end_ms > (pcm.len() / 16) as i64
        || end_ms - start_ms > 3000
    {
        return Ok(());
    }
    // Parakeet alignment is coarse. Keep the consonants at either edge.
    let start = (start_ms as usize * 16).saturating_sub(160 * 16);
    let stop = (end_ms as usize * 16 + 200 * 16).min(pcm.len());
    let mut clip = pcm[start..stop].to_vec();
    clip.resize(clip.len() + 3200, 0.);
    match decode(clip) {
        Ok(retry) => {
            let verified = normalize_phrase(&retry.text).replace(' ', "")
                == expected.to_lowercase().replace(' ', "");
            log::debug!("Term audio recheck: verified={verified}");
            if verified {
                result.text.replace_range(found.range(), expected);
            }
        }
        Err(EngineError::Cancelled) => return Err(EngineError::Cancelled),
        Err(_) => log::debug!("Term audio recheck unavailable, keeping first pass"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Transcript {
        let mut t = Transcript {
            text: "Проверь клад.".into(),
            ..Default::default()
        };
        t.words.resize(2, Default::default());
        t.words[1].text = "клад.".into();
        t.words[1].t0_ms = 800;
        t.words[1].t1_ms = 1300;
        t
    }
    #[test]
    fn only_a_confirmed_term_can_change() {
        for (retry, expected) in [
            ("Claude.", "Проверь Claude."),
            ("Клад", "Проверь клад."),
            ("Claude отправить", "Проверь клад."),
        ] {
            let mut t = sample();
            check(&mut t, &[0.; 32000], |clip| {
                assert!(clip.len() < 32000);
                Ok(Transcript {
                    text: retry.into(),
                    ..Default::default()
                })
            })
            .unwrap();
            assert_eq!(t.text, expected);
        }
    }
    #[test]
    fn requires_alignment_and_propagates_cancel() {
        let mut t = sample();
        assert!(matches!(
            check(&mut t, &[0.; 32000], |_| Err(EngineError::Cancelled)),
            Err(EngineError::Cancelled)
        ));
        t.words.clear();
        check(&mut t, &[0.; 32000], |_| panic!()).unwrap();
        let mut t = sample();
        t.text = "Проверь гражданский кодекс.".into();
        check(&mut t, &[0.; 32000], |_| panic!()).unwrap();
        t.text = "Нашёл клад.".into();
        check(&mut t, &[0.; 32000], |_| panic!()).unwrap();
    }
}
