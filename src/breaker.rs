//! Routines for reading and writing MARC Breaker text
use super::Controlfield;
use super::Field;
use super::Record;
use super::Subfield;

const MARC_BREAKER_SF_DELIMITER: &str = "$";
const MARC_BREAKER_SF_DELIMITER_CHAR: char = '$';
const MARC_BREAKER_SF_DELIMITER_ESCAPE: &str = "{dollar}";

/// `line[range]`, or an error where that would split a character.
fn part<R>(line: &str, range: R) -> Result<&str, String>
where
    R: std::slice::SliceIndex<str, Output = str>,
{
    line.get(range)
        .ok_or_else(|| format!("Invalid breaker line: {line}"))
}

/// Replace bare subfield delimiter values with their escaped version.
pub fn escape_to_breaker(value: &str) -> String {
    value.replace(MARC_BREAKER_SF_DELIMITER, MARC_BREAKER_SF_DELIMITER_ESCAPE)
}

/// Replace escaped subfield delimiter values with the bare version.
pub fn unescape_from_breaker(value: &str) -> String {
    value.replace(MARC_BREAKER_SF_DELIMITER_ESCAPE, MARC_BREAKER_SF_DELIMITER)
}

impl Controlfield {
    /// Generate breaker text for a [`Controlfield`]
    pub fn to_breaker(&self) -> String {
        if !self.content().is_empty() {
            format!("={} {}", self.tag(), escape_to_breaker(self.content()))
        } else {
            format!("={}", self.tag())
        }
    }
}

impl Subfield {
    /// Generate breaker text for a [`Subfield`]
    ///
    /// # Examples
    ///
    /// ```
    /// let sf = marctk::Subfield::new("q", "Howdy, folks").unwrap();
    /// assert_eq!(sf.to_breaker(), "$qHowdy, folks");
    /// ```
    pub fn to_breaker(&self) -> String {
        format!(
            "${}{}",
            escape_to_breaker(self.code()),
            escape_to_breaker(self.content()),
        )
    }
}

impl Field {
    /// Generate breaker text for a [`Field`]
    ///
    /// # Examples
    ///
    /// ```
    /// let mut field = marctk::Field::new("856").unwrap();
    /// field.set_ind1("1");
    /// field.add_subfield("q", "https://example.org").unwrap();
    /// assert_eq!(field.to_breaker(), "=856 1\\$qhttps://example.org");
    /// ```
    pub fn to_breaker(&self) -> String {
        let mut s = format!(
            "={} {}{}",
            self.tag(),
            if self.ind1() == " " {
                "\\"
            } else {
                self.ind1()
            },
            if self.ind2() == " " {
                "\\"
            } else {
                self.ind2()
            },
        );

        for sf in self.subfields() {
            s += sf.to_breaker().as_str();
        }

        s
    }
}

impl Record {
    /// Generate breaker text for a [`Record`]
    ///
    /// # References
    ///
    /// * <https://www.loc.gov/marc/makrbrkr.html>
    pub fn to_breaker(&self) -> String {
        let mut s = format!("=LDR {}", &escape_to_breaker(self.leader()));

        for cfield in self.control_fields() {
            s += format!("\n{}", cfield.to_breaker()).as_str();
        }

        for field in self.fields() {
            s += format!("\n{}", field.to_breaker()).as_str();
        }

        s
    }

    /// Create a MARC [`Record`] from a MARC Breaker string.
    ///
    /// Assumes one record per input string.
    ///
    /// # Examples
    ///
    /// ```
    /// use marctk::Record;
    /// let breaker_str = r#"=LDR 01716cas a2200433 i 4500
    /// =008 071030c20079999nvumr p       0    0eng d
    /// =035 \\$a(OCoLC)ocn179901451
    /// =245 00$aRenoOut.
    /// =336 \\$atext$btxt$2rdacontent
    /// =650 \0$aLesbians$zNevada$zReno$vPeriodicals$0(uri) http://id.loc.gov/authorities/subjects/sh85076160"#;
    /// let record = Record::from_breaker(breaker_str).unwrap();
    ///
    /// assert_eq!(record.leader(), "01716cas a2200433 i 4500");
    ///
    /// let field_035s = record.get_fields("035");
    /// let subfield_contents: Vec<_> = field_035s
    ///     .first()
    ///     .unwrap()
    ///     .subfields()
    ///     .iter()
    ///     .map(|sf| sf.content())
    ///     .collect();
    /// assert_eq!(subfield_contents, ["(OCoLC)ocn179901451"]);
    /// ```
    pub fn from_breaker(breaker: &str) -> Result<Self, String> {
        let breaker = breaker
            .strip_prefix('=')
            .ok_or("Breaker fields must begin with =".to_owned())?;
        let mut record = Record::new();

        for line in breaker.split("\n=") {
            record.add_breaker_line(line)?;
        }

        Ok(record)
    }

    /// Create a MARC [`Record`] from a file containing MARC Breaker text.
    ///
    /// Assumes one record per file.
    pub fn from_breaker_file(filename: &str) -> Result<Self, String> {
        let breaker = std::fs::read_to_string(filename)
            .map_err(|e| format!("Error reading breaker file: {e}"))?;
        Record::from_breaker(&breaker)
    }

    /// Process one line of breaker text (without the = prefix) and append the result to [`self`]
    fn add_breaker_line(&mut self, line: &str) -> Result<(), String> {
        let len = line.len();
        if len < 3 {
            // Skip unusable lines
            return Ok(());
        }

        let tag = part(line, ..3)?;

        if tag.eq("LDR") {
            if len > 4 {
                self.set_leader(unescape_from_breaker(part(line, 4..)?))?;
            }
            return Ok(());
        }

        if tag < "010" {
            let content = if len > 4 {
                unescape_from_breaker(part(line, 4..)?)
            } else {
                "".to_string()
            };
            let cf = Controlfield::new(tag, content)?;
            self.control_fields_mut().push(cf);
            return Ok(());
        }

        let mut field = Field::new(tag)?;

        // There is a space between the tag and the 1st indicator.

        if len > 4 {
            field.set_ind1(part(line, 4..5)?.replace('\\', " "))?;
        }

        if len > 5 {
            field.set_ind2(part(line, 5..6)?.replace('\\', " "))?;
        }

        if len > 6 {
            for sf in part(line, 6..)?.split(MARC_BREAKER_SF_DELIMITER_CHAR) {
                let mut chars = sf.chars();
                let Some(code) = chars.next() else {
                    continue;
                };
                let content = unescape_from_breaker(chars.as_str()); // maybe ""
                field.subfields_mut().push(Subfield::new(code, content)?);
            }
        }

        self.fields_mut().push(field);

        Ok(())
    }
}

#[cfg(test)]
mod breaker_tests {
    #[test]
    fn test_add_breaker_line() {
        let mut record = crate::Record::default();

        assert!(record.add_breaker_line("LDR too short").is_err());

        record
            .add_breaker_line("100 11$aSunshine$b$csquashes")
            .unwrap();
        assert_eq!(record.get_field_values("100", "a")[0], "Sunshine");
        assert_eq!(record.get_field_values("100", "b")[0], "");
    }

    #[test]
    fn test_dollar_signs_round_trip() {
        let mut record = crate::Record::default();
        record.set_leader("00000nam a2200000 a 45$0").unwrap();
        record.add_control_field("001", "id$1").unwrap();
        let field = record.add_data_field("245").unwrap();
        // Parsed indicators are explicit, never the default.
        field.set_ind1(" ").unwrap();
        field.set_ind2(" ").unwrap();
        field.add_subfield("a", "Price $5").unwrap();
        field.add_subfield("b", "$").unwrap();

        let breaker = record.to_breaker();
        assert!(!breaker.contains("Price $"), "{breaker}");
        let back = crate::Record::from_breaker(&breaker).unwrap();
        assert_eq!(back, record);
    }

    #[test]
    fn test_split_characters_are_errors() {
        // Each would slice through a character: the tag, the leader or
        // control field content, an indicator, or a subfield code.
        for line in [
            "22\u{e9} 10$afoo",
            "LDR\u{e9}",
            "008\u{e9}",
            "245 \u{e9}0$afoo",
            "245 1\u{e9}$afoo",
            "245 10$\u{e9}foo",
        ] {
            let mut record = crate::Record::default();
            assert!(record.add_breaker_line(line).is_err(), "{line:?}");
        }
    }

    #[test]
    fn test_reads_multibyte_content() {
        let mut record = crate::Record::default();
        record
            .add_breaker_line("245 10$a\u{e9}t\u{e9}$b\u{3c3}")
            .unwrap();
        assert_eq!(record.get_field_values("245", "a")[0], "\u{e9}t\u{e9}");
        assert_eq!(record.get_field_values("245", "b")[0], "\u{3c3}");
    }
}
