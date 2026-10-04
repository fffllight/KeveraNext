use crate::error::CoreError;
use base64::prelude::*;

pub const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];

pub const MINIMAL_PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0,
    0, 0, 58, 126, 155, 85, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 248, 15, 0, 1, 1, 1, 0, 177,
    56, 246, 20, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            if c & 1 != 0 {
                c = 0xEDB8_8320 ^ (c >> 1);
            } else {
                c >>= 1;
            }
            k += 1;
        }
        table[n] = c;
        n += 1;
    }
    table
};

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        let index = ((crc ^ (byte as u32)) & 0xFF) as usize;
        crc = (crc >> 8) ^ CRC_TABLE[index];
    }
    crc ^ 0xFFFF_FFFFu32
}

struct PngChunk<'a> {
    chunk_type: [u8; 4],
    data: &'a [u8],
    start_offset: usize,
    end_offset: usize,
}

fn parse_png_chunks(png: &[u8]) -> Result<Vec<PngChunk<'_>>, CoreError> {
    if png.len() < 8 || png[..8] != PNG_SIGNATURE {
        return Err(CoreError::card_parse(
            "Invalid PNG signature",
            "parse_png_chunks",
        ));
    }

    let mut offset = 8;
    let mut chunks = Vec::new();
    while offset < png.len() {
        if offset + 12 > png.len() {
            return Err(CoreError::card_parse(
                "Truncated PNG chunk header",
                "parse_png_chunks",
            ));
        }
        let length = u32::from_be_bytes(png[offset..offset + 4].try_into().unwrap()) as usize;
        let chunk_type: [u8; 4] = png[offset + 4..offset + 8].try_into().unwrap();
        let data_start = offset + 8;
        let data_end = data_start + length;
        let crc_end = data_end + 4;
        if crc_end > png.len() {
            return Err(CoreError::card_parse(
                "Truncated PNG chunk data",
                "parse_png_chunks",
            ));
        }
        let expected_crc = u32::from_be_bytes(png[data_end..crc_end].try_into().unwrap());
        let actual_crc = crc32(&png[offset + 4..data_end]);
        if actual_crc != expected_crc {
            return Err(CoreError::card_parse(
                format!(
                    "PNG chunk CRC mismatch for type {:?}",
                    std::str::from_utf8(&chunk_type).unwrap_or("????")
                ),
                "parse_png_chunks",
            ));
        }
        chunks.push(PngChunk {
            chunk_type,
            data: &png[data_start..data_end],
            start_offset: offset,
            end_offset: crc_end,
        });
        offset = crc_end;
        if &chunk_type == b"IEND" {
            break;
        }
    }
    if chunks
        .first()
        .is_none_or(|c| c.chunk_type != *b"IHDR" || c.data.len() != 13)
        || chunks.iter().filter(|c| c.chunk_type == *b"IHDR").count() != 1
        || !chunks.iter().any(|c| c.chunk_type == *b"IDAT")
        || chunks
            .last()
            .is_none_or(|c| c.chunk_type != *b"IEND" || !c.data.is_empty())
        || offset != png.len()
    {
        return Err(CoreError::card_parse(
            "Invalid PNG chunk structure",
            "parse_png_chunks",
        ));
    }
    Ok(chunks)
}

fn parse_text_chunk(data: &[u8]) -> Option<(&str, &[u8])> {
    let null_idx = data.iter().position(|&b| b == 0)?;
    let keyword = std::str::from_utf8(&data[..null_idx]).ok()?;
    let text = &data[null_idx + 1..];
    Some((keyword, text))
}

fn decode_card_payload(text_bytes: &[u8]) -> Result<Vec<u8>, CoreError> {
    let cleaned: Vec<u8> = text_bytes
        .iter()
        .copied()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    match BASE64_STANDARD.decode(&cleaned) {
        Ok(decoded) => Ok(decoded),
        Err(err) => {
            if let Some(&first) = cleaned.first()
                && first == b'{'
            {
                return Ok(text_bytes.to_vec());
            }
            Err(CoreError::card_parse(
                format!("Failed to decode base64 card chunk: {err}"),
                "decode_card_payload",
            ))
        }
    }
}

/// Reads a character card chunk from PNG bytes: `ccv3` has precedence over `chara`.
/// Returns (keyword, raw JSON payload).
pub fn read_card_chunk(png: &[u8]) -> Result<(String, Vec<u8>), CoreError> {
    let chunks = parse_png_chunks(png)?;

    let mut first_ccv3 = None;
    let mut first_chara = None;

    for chunk in chunks {
        if &chunk.chunk_type == b"tEXt"
            && let Some((keyword, text)) = parse_text_chunk(chunk.data)
        {
            if keyword.eq_ignore_ascii_case("ccv3") && first_ccv3.is_none() {
                first_ccv3 = Some((keyword, text));
            } else if keyword.eq_ignore_ascii_case("chara") && first_chara.is_none() {
                first_chara = Some((keyword, text));
            }
        }
    }

    if let Some((keyword, text)) = first_ccv3.or(first_chara) {
        return Ok((keyword.to_owned(), decode_card_payload(text)?));
    }

    Err(CoreError::card_parse(
        "No character card chunk found in PNG",
        "read_card_chunk",
    ))
}

/// Writes multiple `tEXt` chunks to PNG before `IEND`, replacing any existing chunk
/// whose keyword matches any keyword in `chunks_to_write` (case-insensitive).
pub fn write_card_chunks(
    png: &[u8],
    chunks_to_write: &[(&str, &[u8])],
) -> Result<Vec<u8>, CoreError> {
    let chunks = parse_png_chunks(png)?;
    let mut output = Vec::with_capacity(png.len() + 1024);
    output.extend_from_slice(&PNG_SIGNATURE);

    let mut chunks_before_iend = Vec::new();
    let mut iend_chunk = None;

    for chunk in chunks {
        if &chunk.chunk_type == b"IEND" {
            iend_chunk = Some(chunk);
            break;
        }
        if &chunk.chunk_type == b"tEXt"
            && let Some((kw, _)) = parse_text_chunk(chunk.data)
        {
            let matches_to_write = chunks_to_write
                .iter()
                .any(|(new_kw, _)| kw.eq_ignore_ascii_case(new_kw));
            if matches_to_write {
                continue;
            }
        }
        chunks_before_iend.push(chunk);
    }

    for chunk in chunks_before_iend {
        output.extend_from_slice(&png[chunk.start_offset..chunk.end_offset]);
    }

    for &(keyword, json) in chunks_to_write {
        let b64 = BASE64_STANDARD.encode(json);
        let mut data = Vec::with_capacity(keyword.len() + 1 + b64.len());
        data.extend_from_slice(keyword.as_bytes());
        data.push(0x00);
        data.extend_from_slice(b64.as_bytes());

        let len = data.len() as u32;
        output.extend_from_slice(&len.to_be_bytes());
        output.extend_from_slice(b"tEXt");
        output.extend_from_slice(&data);

        let mut crc_buf = Vec::with_capacity(4 + data.len());
        crc_buf.extend_from_slice(b"tEXt");
        crc_buf.extend_from_slice(&data);
        let crc = crc32(&crc_buf);
        output.extend_from_slice(&crc.to_be_bytes());
    }

    if let Some(iend) = iend_chunk {
        output.extend_from_slice(&png[iend.start_offset..iend.end_offset]);
    } else {
        output.extend_from_slice(&0u32.to_be_bytes());
        output.extend_from_slice(b"IEND");
        output.extend_from_slice(&crc32(b"IEND").to_be_bytes());
    }

    Ok(output)
}

#[cfg(test)]
/// Writes a single `tEXt` chunk to PNG, replacing any existing chunk with the same keyword.
pub fn write_card_chunk(png: &[u8], keyword: &str, json: &[u8]) -> Result<Vec<u8>, CoreError> {
    write_card_chunks(png, &[(keyword, json)])
}

/// Writes dual `chara` and `ccv3` chunks to PNG before `IEND`, replacing all existing `chara` and `ccv3` chunks.
pub fn write_card_dual_chunks(
    png: &[u8],
    chara_json: &[u8],
    ccv3_json: &[u8],
) -> Result<Vec<u8>, CoreError> {
    write_card_chunks(png, &[("chara", chara_json), ("ccv3", ccv3_json)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_json_payload_preserves_string_whitespace() {
        let json = br#" {"name":"Alice Smith","description":"two words"} "#;
        let decoded = decode_card_payload(json).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&decoded).unwrap(),
            serde_json::from_slice::<serde_json::Value>(json).unwrap()
        );
    }

    #[test]
    fn valid_ccv3_ignores_invalid_lower_priority_chara() {
        let json = br#"{"spec":"chara_card_v3","data":{"name":"Alice"}}"#;
        let valid = write_card_chunk(MINIMAL_PNG, "ccv3", json).unwrap();
        let data = b"chara\0invalid base64!";
        let mut chunk = Vec::new();
        chunk.extend_from_slice(&(data.len() as u32).to_be_bytes());
        chunk.extend_from_slice(b"tEXt");
        chunk.extend_from_slice(data);
        chunk.extend_from_slice(&crc32(&chunk[4..]).to_be_bytes());

        for offset in [33, valid.len() - 12] {
            let mut png = valid.clone();
            png.splice(offset..offset, chunk.iter().copied());
            let (keyword, payload) = read_card_chunk(&png).unwrap();
            assert_eq!(keyword, "ccv3");
            assert_eq!(payload, json);
        }
    }

    #[test]
    fn read_prefers_ccv3_over_chara() {
        let card_json = br#"{"spec":"chara_card_v3","spec_version":"3.0","data":{"name":"A"}}"#;
        let png = write_card_chunk(
            &write_card_chunk(MINIMAL_PNG, "chara", br#"{"name":"old"}"#).unwrap(),
            "ccv3",
            card_json,
        )
        .unwrap();
        let (keyword, payload) = read_card_chunk(&png).unwrap();
        assert_eq!(keyword, "ccv3");
        assert_eq!(payload, card_json);
    }

    #[test]
    fn read_falls_back_to_chara() {
        let card_json = br#"{"spec":"chara_card_v2","spec_version":"2.0","data":{"name":"B"}}"#;
        let png = write_card_chunk(MINIMAL_PNG, "chara", card_json).unwrap();
        let (keyword, payload) = read_card_chunk(&png).unwrap();
        assert_eq!(keyword, "chara");
        assert_eq!(payload, card_json);
    }

    #[test]
    fn read_missing_chunk_errors() {
        assert!(read_card_chunk(MINIMAL_PNG).is_err());
    }

    #[test]
    fn write_replaces_existing_chunks() {
        let p1 = br#"{"name":"first"}"#;
        let p2 = br#"{"name":"second"}"#;
        let png1 = write_card_chunk(MINIMAL_PNG, "ccv3", p1).unwrap();
        let png2 = write_card_chunk(&png1, "ccv3", p2).unwrap();
        let (kw, payload) = read_card_chunk(&png2).unwrap();
        assert_eq!(kw, "ccv3");
        assert_eq!(payload, p2);
    }

    #[test]
    fn write_dual_chunks_replaces_both_and_reads_ccv3() {
        let chara_json = br#"{"spec":"chara_card_v2","data":{"name":"V2"}}"#;
        let ccv3_json = br#"{"spec":"chara_card_v3","data":{"name":"V3"}}"#;
        let png = write_card_dual_chunks(MINIMAL_PNG, chara_json, ccv3_json).unwrap();
        let (kw, payload) = read_card_chunk(&png).unwrap();
        assert_eq!(kw, "ccv3");
        assert_eq!(payload, ccv3_json);
    }

    #[test]
    fn rejects_chunk_crc_mismatch() {
        let mut png = write_card_chunk(MINIMAL_PNG, "chara", br#"{"name":"test"}"#).unwrap();
        let len = png.len();
        if len > 20 {
            png[len - 15] ^= 0xFF;
        }
        assert!(read_card_chunk(&png).is_err());
    }

    #[test]
    fn rejects_truncated_png() {
        let png = write_card_chunk(MINIMAL_PNG, "chara", br#"{"name":"test"}"#).unwrap();
        assert!(read_card_chunk(&png[..png.len() - 5]).is_err());
        assert!(read_card_chunk(&png[..4]).is_err());
    }
}
