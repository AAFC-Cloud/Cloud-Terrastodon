use std::io;
use std::io::Write;

/// Retain a page of rendered bytes. Stop at the first byte beyond it.
/// Disclosure budgets are calculated by the durable driver.
pub(super) struct AgentChatOutputBuffer {
    bytes: Vec<u8>,
    to_skip: usize,
    limit: usize,
    exceeded: bool,
}

impl AgentChatOutputBuffer {
    pub(super) fn window(offset: usize, limit: usize) -> Self {
        Self {
            bytes: Vec::new(),
            to_skip: offset,
            limit,
            exceeded: false,
        }
    }

    pub(super) fn exceeded(&self) -> bool {
        self.exceeded
    }

    pub(super) fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

impl Write for AgentChatOutputBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.to_skip != 0 && !bytes.is_empty() {
            let skipped = bytes.len().min(self.to_skip);
            self.to_skip -= skipped;
            return Ok(skipped);
        }
        if bytes.is_empty() {
            return Ok(0);
        }
        let written = bytes.len().min(self.limit - self.bytes.len());
        if written > 0 {
            self.bytes.extend_from_slice(&bytes[..written]);
        }
        if written == bytes.len() {
            return Ok(written);
        }
        self.exceeded = true;
        Err(io::Error::new(
            io::ErrorKind::WriteZero,
            "the Agent Chat output byte limit was exceeded",
        ))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_overflow_only_when_bytes_exceed_the_limit() {
        let mut buffer = AgentChatOutputBuffer::window(0, 2);
        buffer.write_all(b"12").unwrap();
        buffer.write_all(b"").unwrap();
        assert!(!buffer.exceeded());
        assert!(buffer.write_all(b"3").is_err());
        assert!(buffer.exceeded());
        assert_eq!(buffer.into_bytes(), b"12");
    }

    #[test]
    fn keeps_only_the_requested_window_across_writes() {
        let mut buffer = AgentChatOutputBuffer::window(3, 2);
        buffer.write_all(b"12").unwrap();
        buffer.write_all(b"34").unwrap();
        assert!(buffer.write_all(b"56").is_err());
        assert!(buffer.exceeded());
        assert_eq!(buffer.into_bytes(), b"45");
    }
}
