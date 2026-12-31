/// A text that has to be in a list: `one_of!(/** docs */ Name, ["a", "b"]);`
macro_rules! one_of {
    ($(#[doc = $doc:literal])* $name:ident, [$($value:literal),* $(,)?]) => {
        $(#[doc = $doc])*
        #[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
        pub struct $name(&'static str);

        impl $name {
            pub const VALUES: &'static [&'static str] = &[$($value),*];

            pub fn as_str(self) -> &'static str {
                self.0
            }
        }

        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = <String as serde::Deserialize>::deserialize(deserializer)?;
                let known = Self::VALUES.iter().find(|value| **value == text);
                known.map(|value| Self(value)).ok_or_else(|| serde::de::Error::unknown_variant(&text, Self::VALUES))
            }
        }

        impl schemars::JsonSchema for $name {
            fn inline_schema() -> bool {
                true
            }

            fn schema_name() -> std::borrow::Cow<'static, str> {
                stringify!($name).into()
            }

            fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
                let doc = concat!($($doc),*).trim();
                schemars::json_schema!({"type": "string", "enum": Self::VALUES, "description": doc})
            }
        }
    };
}

pub(crate) use one_of;
