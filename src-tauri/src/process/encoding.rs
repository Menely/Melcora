//! Decoding of external process output (UTF-8 and Windows-1251).

use crate::OutputEncoding;

/// Mapping table from Windows-1251 bytes `0x80..=0xFF` to Unicode characters.
#[rustfmt::skip]
const CP1251_HIGH_TABLE: [char; 128] = [
    '\u{0402}', '\u{0403}', '\u{201A}', '\u{0453}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{20AC}', '\u{2030}', '\u{0409}', '\u{2039}', '\u{040A}', '\u{040C}', '\u{040B}', '\u{040F}',
    '\u{0452}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{FFFD}', '\u{2122}', '\u{0459}', '\u{203A}', '\u{045A}', '\u{045C}', '\u{045B}', '\u{045F}',
    '\u{00A0}', '\u{040E}', '\u{045E}', '\u{0408}', '\u{00A4}', '\u{0490}', '\u{00A6}', '\u{00A7}',
    '\u{0401}', '\u{00A9}', '\u{0404}', '\u{00AB}', '\u{00AC}', '\u{00AD}', '\u{00AE}', '\u{0407}',
    '\u{00B0}', '\u{00B1}', '\u{0406}', '\u{0456}', '\u{0491}', '\u{00B5}', '\u{00B6}', '\u{00B7}',
    '\u{0451}', '\u{2116}', '\u{0454}', '\u{00BB}', '\u{0458}', '\u{0405}', '\u{0455}', '\u{0457}',
    '\u{0410}', '\u{0411}', '\u{0412}', '\u{0413}', '\u{0414}', '\u{0415}', '\u{0416}', '\u{0417}',
    '\u{0418}', '\u{0419}', '\u{041A}', '\u{041B}', '\u{041C}', '\u{041D}', '\u{041E}', '\u{041F}',
    '\u{0420}', '\u{0421}', '\u{0422}', '\u{0423}', '\u{0424}', '\u{0425}', '\u{0426}', '\u{0427}',
    '\u{0428}', '\u{0429}', '\u{042A}', '\u{042B}', '\u{042C}', '\u{042D}', '\u{042E}', '\u{042F}',
    '\u{0430}', '\u{0431}', '\u{0432}', '\u{0433}', '\u{0434}', '\u{0435}', '\u{0436}', '\u{0437}',
    '\u{0438}', '\u{0439}', '\u{043A}', '\u{043B}', '\u{043C}', '\u{043D}', '\u{043E}', '\u{043F}',
    '\u{0440}', '\u{0441}', '\u{0442}', '\u{0443}', '\u{0444}', '\u{0445}', '\u{0446}', '\u{0447}',
    '\u{0448}', '\u{0449}', '\u{044A}', '\u{044B}', '\u{044C}', '\u{044D}', '\u{044E}', '\u{044F}',
];

/// Decodes a byte slice into a string using the selected process output encoding.
#[must_use]
pub fn decode_output(bytes: &[u8], encoding: OutputEncoding) -> String {
    match encoding {
        OutputEncoding::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
        OutputEncoding::Windows1251 => {
            let mut result = String::with_capacity(bytes.len());
            for &byte in bytes {
                if byte < 0x80 {
                    result.push(char::from(byte));
                } else {
                    result.push(CP1251_HIGH_TABLE[usize::from(byte - 0x80)]);
                }
            }
            result
        }
    }
}

/// Borrows valid UTF-8 output instead of allocating for every progress line.
pub(crate) fn decode_output_borrowed(
    bytes: &[u8],
    encoding: OutputEncoding,
) -> std::borrow::Cow<'_, str> {
    match encoding {
        OutputEncoding::Utf8 => String::from_utf8_lossy(bytes),
        OutputEncoding::Windows1251 if bytes.is_ascii() => String::from_utf8_lossy(bytes),
        OutputEncoding::Windows1251 => std::borrow::Cow::Owned(decode_output(bytes, encoding)),
    }
}

#[cfg(test)]
mod allocation_tests {
    use super::*;
    #[test]
    fn valid_utf8_progress_borrows_the_input_buffer() {
        let bytes = b"frame=200 time=00:00:08.00";
        let decoded = decode_output_borrowed(bytes, OutputEncoding::Utf8);
        assert!(matches!(decoded, std::borrow::Cow::Borrowed(_)));
        assert_eq!(decoded, "frame=200 time=00:00:08.00");
    }
    #[test]
    fn invalid_utf8_progress_keeps_lossy_decoding() {
        assert_eq!(
            decode_output_borrowed(b"ok\xff", OutputEncoding::Utf8),
            "ok\u{fffd}"
        );
    }
}
