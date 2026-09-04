use crate::error::CoreError;

const MAX_SSE_LINE_BYTES: usize = 1024 * 1024;
const MAX_SSE_EVENT_BYTES: usize = 8 * 1024 * 1024;
const MAX_SSE_PUSH_BYTES: usize = 16 * 1024 * 1024;

#[derive(Default)]
pub(super) struct SseDecoder {
    buffer: Vec<u8>,
    data_lines: Vec<Vec<u8>>,
    data_bytes: usize,
    skip_lf: bool,
    first_line_processed: bool,
}

impl SseDecoder {
    pub(super) fn push(&mut self, bytes: &[u8]) -> Result<Vec<String>, CoreError> {
        if bytes.len() > MAX_SSE_PUSH_BYTES
            || self.buffer.len().saturating_add(bytes.len()) > MAX_SSE_PUSH_BYTES
        {
            return Err(CoreError::protocol(
                "SSE input chunk exceeded the size limit",
            ));
        }
        // The trailing buffer was already checked for line endings by the previous push.
        let previously_scanned = self.buffer.len();
        self.buffer.extend_from_slice(bytes);
        let mut events = Vec::new();
        let mut consumed = 0;
        while consumed < self.buffer.len() {
            if self.skip_lf {
                self.skip_lf = false;
                if self.buffer[consumed] == b'\n' {
                    consumed += 1;
                    continue;
                }
            }
            let scan_start = consumed.max(previously_scanned);
            let Some(relative_newline) = self.buffer[scan_start..]
                .iter()
                .position(|byte| matches!(byte, b'\r' | b'\n'))
            else {
                break;
            };
            let newline = scan_start + relative_newline;
            let line = self.buffer[consumed..newline].to_vec();
            self.skip_lf = self.buffer[newline] == b'\r';
            consumed = newline + 1;
            self.process_line(&line, &mut events)?;
        }
        if consumed > 0 {
            self.buffer.drain(..consumed);
        }
        if self.buffer.len() > MAX_SSE_LINE_BYTES {
            return Err(CoreError::protocol("SSE line exceeded the size limit"));
        }
        Ok(events)
    }

    pub(super) fn finish(&mut self) -> Result<Vec<String>, CoreError> {
        let mut events = Vec::new();
        if !self.buffer.is_empty() {
            let mut line = std::mem::take(&mut self.buffer);
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            self.process_line(&line, &mut events)?;
        }
        if !self.data_lines.is_empty() {
            self.dispatch(&mut events)?;
        }
        Ok(events)
    }

    fn process_line(&mut self, line: &[u8], events: &mut Vec<String>) -> Result<(), CoreError> {
        let line = if !self.first_line_processed {
            self.first_line_processed = true;
            line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line)
        } else {
            line
        };
        if line.len() > MAX_SSE_LINE_BYTES {
            return Err(CoreError::protocol("SSE line exceeded the size limit"));
        }
        if line.is_empty() {
            self.dispatch(events)?;
            return Ok(());
        }
        if line[0] == b':' {
            return Ok(());
        }
        let Some(colon) = line.iter().position(|byte| *byte == b':') else {
            return Ok(());
        };
        if &line[..colon] != b"data" {
            return Ok(());
        }
        let mut value = &line[colon + 1..];
        if value.first() == Some(&b' ') {
            value = &value[1..];
        }
        let separator_bytes = usize::from(!self.data_lines.is_empty());
        let next_size = self
            .data_bytes
            .saturating_add(separator_bytes)
            .saturating_add(value.len());
        if next_size > MAX_SSE_EVENT_BYTES {
            return Err(CoreError::protocol("SSE event exceeded the size limit"));
        }
        self.data_lines.push(value.to_vec());
        self.data_bytes = next_size;
        Ok(())
    }

    fn dispatch(&mut self, events: &mut Vec<String>) -> Result<(), CoreError> {
        if self.data_lines.is_empty() {
            return Ok(());
        }
        let mut data = Vec::with_capacity(self.data_bytes);
        for (index, line) in self.data_lines.drain(..).enumerate() {
            if index > 0 {
                data.push(b'\n');
            }
            data.extend_from_slice(&line);
        }
        self.data_bytes = 0;
        events.push(String::from_utf8(data).map_err(|error| {
            CoreError::protocol(format!("SSE data was not valid UTF-8: {error}"))
        })?);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "manual release-mode performance measurement"]
    fn benchmark_fragmented_sse_line() {
        use std::{hint::black_box, time::Instant};

        for size in [4_096, 65_536, 524_288] {
            let input = format!("data: {}\n\n", "x".repeat(size));
            let mut samples = Vec::new();
            for _ in 0..21 {
                let mut decoder = SseDecoder::default();
                let start = Instant::now();
                let mut events = Vec::new();
                for chunk in black_box(input.as_bytes()).chunks(64) {
                    events.extend(decoder.push(chunk).unwrap());
                }
                samples.push(start.elapsed());
                assert_eq!(events, ["x".repeat(size)]);
            }
            samples.sort();
            eprintln!(
                "fragmented_sse bytes={size} chunk=64 median={:?} p95={:?}",
                samples[10], samples[19]
            );
        }
    }

    #[test]
    fn frames_cr_and_split_crlf_without_delaying_dispatch() {
        let mut decoder = SseDecoder::default();
        assert_eq!(decoder.push(b"data: first\r\r").unwrap(), ["first"]);
        assert!(decoder.push(b"\ndata: second\r").unwrap().is_empty());
        assert!(decoder.push(b"\ndata: third\r").unwrap().is_empty());
        assert_eq!(decoder.push(b"\n\r").unwrap(), ["second\nthird"]);
        assert!(decoder.push(b"\n").unwrap().is_empty());
        assert!(decoder.finish().unwrap().is_empty());
    }

    #[test]
    fn fragmented_long_lines_preserve_events_and_unterminated_tail() {
        let long = "你好🙂".repeat(100);
        let input = format!("data: {long}\r\ndata: second\r\n\r\ndata: third\n\ndata: tail");
        for chunk_size in [1, 7, 64, 1024, input.len()] {
            let mut decoder = SseDecoder::default();
            let mut events = Vec::new();
            for chunk in input.as_bytes().chunks(chunk_size) {
                events.extend(decoder.push(chunk).unwrap());
                assert!(decoder.push(&[]).unwrap().is_empty());
            }
            events.extend(decoder.finish().unwrap());
            assert_eq!(
                events,
                [format!("{long}\nsecond"), "third".into(), "tail".into()]
            );
        }
    }

    #[test]
    fn strips_only_initial_bom_even_when_fragmented() {
        let mut decoder = SseDecoder::default();
        let mut events = Vec::new();
        for byte in "\u{feff}data: first\n\ndata: \u{feff}second\n\n".as_bytes() {
            events.extend(decoder.push(&[*byte]).unwrap());
        }
        assert_eq!(events, ["first", "\u{feff}second"]);
    }

    #[test]
    fn frames_fragmented_crlf_comments_and_multiple_events() {
        let mut decoder = SseDecoder::default();
        let mut events = Vec::new();
        for chunk in [
            b": keep-alive\r\ndat".as_slice(),
            b"a: first\r\ndata: second\r\n\r\ndata: third\n\n",
        ] {
            events.extend(decoder.push(chunk).unwrap());
        }
        assert_eq!(events, ["first\nsecond", "third"]);
    }

    #[test]
    fn preserves_utf8_split_across_network_chunks() {
        let bytes = "data: 你好🙂\n\n".as_bytes();
        let split = bytes.iter().position(|byte| *byte >= 0x80).unwrap() + 1;
        let mut decoder = SseDecoder::default();
        assert!(decoder.push(&bytes[..split]).unwrap().is_empty());
        assert_eq!(decoder.push(&bytes[split..]).unwrap(), ["你好🙂"]);
    }

    #[test]
    fn rejects_unbounded_lines_and_events() {
        let mut decoder = SseDecoder::default();
        let oversized_line = vec![b'x'; MAX_SSE_LINE_BYTES + 1];
        assert!(decoder.push(&oversized_line).is_err());

        let mut decoder = SseDecoder {
            data_bytes: MAX_SSE_EVENT_BYTES,
            ..Default::default()
        };
        decoder.data_lines.push(Vec::new());
        assert!(decoder.process_line(b"data: x", &mut Vec::new()).is_err());
    }

    #[test]
    fn decodes_many_short_lines_in_one_push() {
        let input = "data: x\n\n".repeat(20_000);
        let mut decoder = SseDecoder::default();
        let events = decoder.push(input.as_bytes()).unwrap();
        assert_eq!(events.len(), 20_000);
        assert!(events.iter().all(|event| event == "x"));
        assert!(decoder.buffer.is_empty());
    }
}
