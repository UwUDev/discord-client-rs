use std::io;
use zstd::stream::raw::{Decoder, InBuffer, Operation, OutBuffer};

// one zstd stream for the whole connection, each message ends with a flush
pub(crate) struct ZstdStream(Decoder<'static>);

impl ZstdStream {
    pub(crate) fn new() -> io::Result<Self> {
        Ok(Self(Decoder::new()?))
    }

    pub(crate) fn decompress(&mut self, data: &[u8]) -> io::Result<Vec<u8>> {
        let mut out = Vec::with_capacity(data.len() * 4);
        let mut buf = vec![0; 128 * 1024];
        let mut input = InBuffer::around(data);
        loop {
            let mut output = OutBuffer::around(&mut buf[..]);
            self.0.run(&mut input, &mut output)?;
            let n = output.pos();
            out.extend_from_slice(&buf[..n]);
            if input.pos() == data.len() && n < buf.len() {
                return Ok(out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn messages_share_one_stream() {
        let messages = [
            "{\"op\":10}".to_string(),
            "é".repeat(500_000),
            "{\"op\":11}".to_string(),
        ];
        let mut encoder = zstd::stream::write::Encoder::new(Vec::new(), 3).unwrap();
        let mut decoder = ZstdStream::new().unwrap();
        for message in &messages {
            encoder.write_all(message.as_bytes()).unwrap();
            encoder.flush().unwrap();
            let frame = std::mem::take(encoder.get_mut());
            assert_eq!(decoder.decompress(&frame).unwrap(), message.as_bytes());
        }
    }

    #[test]
    fn broken_data_is_an_error() {
        assert!(
            ZstdStream::new()
                .unwrap()
                .decompress(b"not zstd data")
                .is_err()
        );
    }
}
