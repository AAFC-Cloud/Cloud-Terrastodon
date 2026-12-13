use std::io;
use std::io::Write;

/// Retains one byte window, reports overflow separately from rendering errors,
/// and can keep counting discarded bytes up to a cap for size estimates.
pub(super) struct AgentChatOutputBuffer {
    bytes: Vec<u8>,
    to_skip: usize,
    limit: usize,
    max_count_bytes: usize,
    total_bytes: usize,
    exceeded: bool,
    count_capped: bool,
}

impl AgentChatOutputBuffer {
    pub(super) fn new(limit: usize) -> Self {
        Self::window(0, limit)
    }

    pub(super) fn window(offset: usize, limit: usize) -> Self {
        Self {
            bytes: Vec::new(),
            to_skip: offset,
            limit,
            // Paged previews stop at the first byte past the window.
            max_count_bytes: limit,
            total_bytes: 0,
            exceeded: false,
            count_capped: false,
        }
    }

    pub(super) fn with_count_cap(mut self, max_count_bytes: usize) -> Self {
        self.max_count_bytes = max_count_bytes;
        self
    }

    pub(super) fn exceeded(&self) -> bool {
        self.exceeded
    }

    /// Bytes accepted after the window offset, including discarded overflow
    /// counted up to the configured cap.
    pub(super) fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    /// Whether overflow counting stopped at the count cap.
    pub(super) fn count_capped(&self) -> bool {
        self.count_capped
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
            self.total_bytes = self.total_bytes.saturating_add(written);
        }
        if written == bytes.len() {
            return Ok(written);
        }
        self.exceeded = true;
        if self.total_bytes >= self.max_count_bytes {
            self.count_capped = true;
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "the Agent Chat output byte limit was exceeded",
            ));
        }
        let overflow = bytes.len() - written;
        let remaining_count = self.max_count_bytes - self.total_bytes;
        self.total_bytes = self
            .total_bytes
            .saturating_add(overflow.min(remaining_count));
        if self.total_bytes >= self.max_count_bytes {
            self.count_capped = true;
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "the Agent Chat output byte limit was exceeded",
            ));
        }
        // The bytes past the window are discarded, but consuming them lets the
        // caller keep writing so overflow can be counted up to the cap.
        Ok(bytes.len())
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
        let mut buffer = AgentChatOutputBuffer::new(2);
        buffer.write_all(b"12").unwrap();
        buffer.write_all(b"").unwrap();
        assert!(!buffer.exceeded());
        assert!(buffer.write_all(b"3").is_err());
        assert!(buffer.exceeded());
        assert!(buffer.count_capped());
        assert_eq!(buffer.total_bytes(), 2);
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

    #[test]
    fn counts_overflow_without_allocating_past_the_limit() {
        let mut buffer = AgentChatOutputBuffer::new(2).with_count_cap(5);
        buffer.write_all(b"12").unwrap();
        // Overflow is consumed but not stored, and counting continues.
        buffer.write_all(b"3").unwrap();
        assert!(buffer.exceeded());
        assert!(!buffer.count_capped());
        assert_eq!(buffer.total_bytes(), 3);
        // Reaching the count cap terminates the write.
        assert!(buffer.write_all(b"45").is_err());
        assert!(buffer.count_capped());
        assert_eq!(buffer.total_bytes(), 5);
        assert_eq!(buffer.into_bytes(), b"12");
    }

    #[test]
    fn zero_count_cap_terminates_on_the_first_overflow() {
        let mut buffer = AgentChatOutputBuffer::new(1).with_count_cap(0);
        buffer.write_all(b"1").unwrap();
        assert!(buffer.write_all(b"2").is_err());
        assert!(buffer.exceeded());
        assert!(buffer.count_capped());
        assert_eq!(buffer.total_bytes(), 1);
    }
}
