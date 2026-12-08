pub fn strip_ssml(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }

    // Remove XML/SSML tags (<...>)
    let mut no_tags = String::with_capacity(text.len());
    let mut in_tag = false;
    for ch in text.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                if in_tag {
                    in_tag = false;
                    no_tags.push(' ');
                } else {
                    no_tags.push(ch);
                }
            }
            _ if !in_tag => no_tags.push(ch),
            _ => {}
        }
    }

    let decoded = no_tags
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'");

    // Collapse whitespace
    let mut out = String::with_capacity(decoded.len());
    for word in decoded.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

pub fn fix_wav_header_sizes(wav: &mut [u8]) {
    if wav.len() < 44 {
        return;
    }
    if &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return;
    }

    let riff_size = (wav.len() - 8) as u32;
    wav[4..8].copy_from_slice(&riff_size.to_le_bytes());

    let mut pos: usize = 12;
    while pos + 8 <= wav.len() {
        if &wav[pos..pos + 4] == b"data" {
            let data_size = (wav.len() - (pos + 8)) as u32;
            wav[pos + 4..pos + 8].copy_from_slice(&data_size.to_le_bytes());
            return;
        }
        let chunk_size = u32::from_le_bytes([wav[pos + 4], wav[pos + 5], wav[pos + 6], wav[pos + 7]]) as usize;
        let pad = chunk_size & 1;
        let Some(next) = pos.checked_add(8).and_then(|v| v.checked_add(chunk_size)).and_then(|v| v.checked_add(pad)) else {
            break;
        };
        if next <= pos + 8 || next > wav.len() {
            break;
        }
        pos = next;
    }

    let limit = wav.len().saturating_sub(8).min(256);
    for i in 12..=limit {
        if &wav[i..i + 4] == b"data" {
            let data_size = (wav.len() - (i + 8)) as u32;
            wav[i + 4..i + 8].copy_from_slice(&data_size.to_le_bytes());
            return;
        }
    }
}
