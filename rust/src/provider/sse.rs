use crate::error::CoreError;

#[derive(Default)]
pub(super) struct SseDecoder {
    buffer: Vec<u8>,
    data_lines: Vec<Vec<u8>>,
}

impl SseDecoder {
    pub(super) fn push(&mut self, bytes: &[u8]) -> Result<Vec<String>, CoreError> {
        self.buffer.extend_from_slice(bytes);
        let mut events = Vec::new();
        while let Some(newline) = self.buffer.iter().position(|byte| *byte == b'\n') {
            let mut line = self.buffer.drain(..=newline).collect::<Vec<_>>();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            self.process_line(&line, &mut events)?;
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
        self.data_lines.push(value.to_vec());
        Ok(())
    }

    fn dispatch(&mut self, events: &mut Vec<String>) -> Result<(), CoreError> {
        if self.data_lines.is_empty() {
            return Ok(());
        }
        let byte_len = self.data_lines.iter().map(Vec::len).sum::<usize>()
            + self.data_lines.len().saturating_sub(1);
        let mut data = Vec::with_capacity(byte_len);
        for (index, line) in self.data_lines.drain(..).enumerate() {
            if index > 0 {
                data.push(b'\n');
            }
            data.extend_from_slice(&line);
        }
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
}
