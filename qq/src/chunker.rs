//! Alyshia's chunking rule: `24567` as five loose items overloads working
//! memory; `24 56 7` as three chunks doesn't. Qumi chunks everything first
//! and only holds active chunks.

/// Split text into chunks: words, number groups, phonics pieces for long words.
pub fn chunk(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut cur_is_digit: Option<bool> = None;
    for ch in text.chars() {
        if ch.is_alphanumeric() || ch == '\'' {
            let d = ch.is_ascii_digit();
            if let Some(prev) = cur_is_digit {
                if prev != d && !cur.is_empty() {
                    push_chunk(&mut out, &cur);
                    cur.clear();
                }
            }
            cur_is_digit = Some(d);
            cur.push(ch.to_ascii_lowercase());
        } else if !cur.is_empty() {
            push_chunk(&mut out, &cur);
            cur.clear();
            cur_is_digit = None;
        }
    }
    if !cur.is_empty() {
        push_chunk(&mut out, &cur);
    }
    out
}

fn push_chunk(out: &mut Vec<String>, raw: &str) {
    let raw = raw.trim_matches('\'');
    if raw.is_empty() {
        return;
    }
    if raw.chars().all(|c| c.is_ascii_digit()) {
        // Number grouping: pairs from the left, leftover single. 24567 -> 24 56 7
        let bytes: Vec<char> = raw.chars().collect();
        let mut i = 0;
        while i < bytes.len() {
            let take = if bytes.len() - i == 1 { 1 } else { 2 };
            out.push(bytes[i..i + take].iter().collect());
            i += take;
        }
    } else if raw.len() > 9 {
        // Long word: phonics-ish pieces split after vowel groups.
        for piece in phonics_pieces(raw) {
            out.push(piece);
        }
    } else {
        out.push(raw.to_string());
    }
}

fn phonics_pieces(word: &str) -> Vec<String> {
    let vowels = "aeiouy";
    let mut pieces = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = word.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        cur.push(c);
        let next_is_consonant = chars
            .get(i + 1)
            .map(|n| !vowels.contains(*n))
            .unwrap_or(false);
        if cur.len() >= 3 && vowels.contains(c) && next_is_consonant && i + 2 < chars.len() {
            pieces.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        if let Some(last) = pieces.last_mut() {
            if cur.len() < 3 {
                last.push_str(&cur);
                return pieces;
            }
        }
        pieces.push(cur);
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_chunk_like_alyshia() {
        assert_eq!(chunk("24567"), vec!["24", "56", "7"]);
        assert_eq!(chunk("42"), vec!["42"]);
        assert_eq!(chunk("7"), vec!["7"]);
    }

    #[test]
    fn words_and_punctuation() {
        assert_eq!(
            chunk("Apple is RED!"),
            vec!["apple", "is", "red"]
        );
    }

    #[test]
    fn long_words_become_phonics_pieces() {
        let pieces = chunk("flairiumos");
        assert!(pieces.len() > 1, "got {pieces:?}");
        assert_eq!(pieces.concat(), "flairiumos");
    }
}
