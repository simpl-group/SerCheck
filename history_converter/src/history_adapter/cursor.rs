use anyhow::{Result, anyhow, bail};

pub(crate) struct ByteCursor<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> ByteCursor<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    pub(crate) fn is_eof(&self) -> bool {
        self.offset >= self.bytes.len()
    }

    pub(crate) fn read_u8(&mut self) -> Result<u8> {
        let byte = *self
            .bytes
            .get(self.offset)
            .ok_or_else(|| anyhow!("unexpected EOF at byte {}", self.offset))?;
        self.offset += 1;
        Ok(byte)
    }

    pub(crate) fn read_i64_le(&mut self) -> Result<i64> {
        let bytes = self.read_exact(8)?;
        Ok(i64::from_le_bytes(
            bytes.try_into().expect("slice length is checked"),
        ))
    }

    pub(crate) fn read_i64_be(&mut self) -> Result<i64> {
        let bytes = self.read_exact(8)?;
        Ok(i64::from_be_bytes(
            bytes.try_into().expect("slice length is checked"),
        ))
    }

    pub(crate) fn read_bool(&mut self) -> Result<bool> {
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            other => bail!("invalid bool byte {other} at offset {}", self.offset - 1),
        }
    }

    pub(crate) fn read_string_with_le_len(&mut self, field_name: &str) -> Result<String> {
        let len = self.read_len_le(field_name)?;
        let bytes = self.read_exact(len)?;
        String::from_utf8(bytes.to_vec())
            .map_err(|err| anyhow!("invalid UTF-8 while reading {field_name}: {err}"))
    }

    pub(crate) fn read_len_le(&mut self, field_name: &str) -> Result<usize> {
        let value = self.read_i64_le()?;
        usize::try_from(value)
            .map_err(|_| anyhow!("{field_name} must be non-negative, got {value}"))
    }

    pub(crate) fn finish(self) -> Result<()> {
        if self.offset == self.bytes.len() {
            Ok(())
        } else {
            bail!(
                "decoded {} bytes but {} bytes remain",
                self.offset,
                self.bytes.len() - self.offset
            )
        }
    }

    fn read_exact(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or_else(|| anyhow!("offset overflow"))?;
        let bytes = self
            .bytes
            .get(self.offset..end)
            .ok_or_else(|| anyhow!("unexpected EOF at byte {}", self.offset))?;
        self.offset = end;
        Ok(bytes)
    }
}
