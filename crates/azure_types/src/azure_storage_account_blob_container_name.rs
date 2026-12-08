use crate::slug::Slug;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use compact_str::CompactString;
use eyre::WrapErr;
use eyre::bail;
use facet::Facet;
use std::ops::Deref;
use std::str::FromStr;

const STORAGE_ACCOUNT_NAMING_RULES_URL: &str = "https://learn.microsoft.com/en-us/azure/azure-resource-manager/management/resource-name-rules#microsoftstorage";

/// A blob container name, including Azure's documented special containers.
///
/// Ordinary names follow the [container naming rules](https://learn.microsoft.com/en-us/rest/api/storageservices/naming-and-referencing-containers--blobs--and-metadata#container-names).
/// Azure also defines [`$root`](https://learn.microsoft.com/en-us/rest/api/storageservices/working-with-the-root-container),
/// [`$web`](https://learn.microsoft.com/en-us/azure/storage/blobs/storage-blob-static-website),
/// [`$logs`](https://learn.microsoft.com/en-us/azure/storage/common/storage-analytics-logging),
/// and [`$blobchangefeed`](https://learn.microsoft.com/en-us/azure/storage/blobs/storage-blob-change-feed).
/// Accepting these identities does not imply that each listing API returns them.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Facet)]
#[facet(json::proxy = String)]
pub struct AzureStorageAccountBlobContainerName {
    inner: CompactString,
}
crate::impl_facet_string_proxy!(AzureStorageAccountBlobContainerName, value => value.to_string());
impl Slug for AzureStorageAccountBlobContainerName {
    fn try_new(name: impl Into<CompactString>) -> eyre::Result<Self> {
        let inner = name.into();
        validate_storage_account_blob_container_name(&inner)?;
        Ok(Self { inner })
    }

    fn validate_slug(&self) -> eyre::Result<()> {
        validate_storage_account_blob_container_name(&self.inner)?;
        Ok(())
    }
}

fn validate_storage_account_blob_container_name(value: &str) -> eyre::Result<()> {
    validate_storage_account_blob_container_name_inner(value)
        .wrap_err_with(|| format!("Invalid storage account blob container name: {}", value))
        .wrap_err(STORAGE_ACCOUNT_NAMING_RULES_URL)
}

fn validate_storage_account_blob_container_name_inner(value: &str) -> eyre::Result<()> {
    if matches!(value, "$root" | "$web" | "$logs" | "$blobchangefeed") {
        return Ok(());
    }
    // Check length requirements (3-63 characters)
    let char_count = value.chars().count();
    if !(3..=63).contains(&char_count) {
        bail!(
            "Storage account blob container name must be between 3 and 63 characters, got {}",
            char_count
        );
    }

    let chars: Vec<char> = value.chars().collect();

    // Check that it starts with lowercase letter or number
    if let Some(first_char) = chars.first() {
        if !first_char.is_ascii_lowercase() && !first_char.is_ascii_digit() {
            bail!(
                "Storage account blob container name must start with a lowercase letter or number"
            );
        }
    } else {
        bail!("Storage account blob container name cannot be empty");
    }

    if !chars
        .last()
        .is_some_and(|last| last.is_ascii_lowercase() || last.is_ascii_digit())
    {
        bail!("Storage account blob container name must end with lowercase letter or number");
    }

    for (i, &char) in chars.iter().enumerate() {
        // Check for valid characters (lowercase letters, numbers, hyphens)
        if !char.is_ascii_lowercase() && !char.is_ascii_digit() && char != '-' {
            bail!(
                "Storage account blob container name contains invalid character '{}' at position {}",
                char,
                i
            );
        }

        // Check for consecutive hyphens
        if char == '-' && i > 0 && chars[i - 1] == '-' {
            bail!(
                "Storage account blob container name cannot contain consecutive hyphens at position {}",
                i - 1
            );
        }
    }

    Ok(())
}

impl FromStr for AzureStorageAccountBlobContainerName {
    type Err = eyre::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        AzureStorageAccountBlobContainerName::try_new(s)
    }
}
impl TryFrom<&str> for AzureStorageAccountBlobContainerName {
    type Error = eyre::Error;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        AzureStorageAccountBlobContainerName::try_new(value)
    }
}
impl std::fmt::Display for AzureStorageAccountBlobContainerName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.inner)
    }
}
impl Deref for AzureStorageAccountBlobContainerName {
    type Target = CompactString;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}
impl TryFrom<CompactString> for AzureStorageAccountBlobContainerName {
    type Error = eyre::Error;

    fn try_from(value: CompactString) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}
impl From<AzureStorageAccountBlobContainerName> for CompactString {
    fn from(value: AzureStorageAccountBlobContainerName) -> Self {
        value.inner
    }
}

impl<'a> Arbitrary<'a> for AzureStorageAccountBlobContainerName {
    fn arbitrary(u: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        // Get length in 3-63
        let len = u.int_in_range(3..=63)?;

        // Characters for first position (must be letter or number)
        let start_choices = ('a'..='z').chain('0'..='9').collect::<Vec<_>>();

        // Characters for remaining positions (letters, numbers, hyphens)
        let all_choices = ('a'..='z')
            .chain('0'..='9')
            .chain(['-'])
            .collect::<Vec<_>>();

        let mut name = String::with_capacity(len);

        // First character must be letter or number
        let first_char = *u.choose(&start_choices)?;
        name.push(first_char);

        // Generate remaining characters
        for index in 1..len {
            let char = if index == len - 1 {
                *u.choose(&start_choices)?
            } else {
                *u.choose(&all_choices)?
            };

            // Avoid consecutive hyphens
            if char == '-' && name.ends_with('-') {
                // If we would create consecutive hyphens, use a letter instead
                let safe_char = *u.choose(&('a'..='z').collect::<Vec<_>>())?;
                name.push(safe_char);
            } else {
                name.push(char);
            }
        }

        AzureStorageAccountBlobContainerName::try_new(CompactString::from(name))
            .map_err(|_| arbitrary::Error::IncorrectFormat)
    }
}

cloud_terrastodon_registry::register_thing!(AzureStorageAccountBlobContainerName);
cloud_terrastodon_registry::register_arbitrary!(AzureStorageAccountBlobContainerName);
cloud_terrastodon_registry::register_thing!(
    collection std::collections::HashSet<AzureStorageAccountBlobContainerName>
);
cloud_terrastodon_registry::register_arbitrary!(
    std::collections::HashSet<AzureStorageAccountBlobContainerName>
);

#[cfg(test)]
mod test {
    use crate::AzureStorageAccountBlobContainerName;
    use crate::slug::Slug;
    use arbitrary::Arbitrary;
    use arbitrary::Unstructured;
    use rand::RngExt;

    #[test]
    pub fn validation() -> eyre::Result<()> {
        // Valid cases
        assert!(AzureStorageAccountBlobContainerName::try_new("abc").is_ok()); // minimum length
        assert!(AzureStorageAccountBlobContainerName::try_new("bruh").is_ok()); // lowercase letters
        assert!(AzureStorageAccountBlobContainerName::try_new("123").is_ok()); // numbers only
        assert!(AzureStorageAccountBlobContainerName::try_new("a1b2c3").is_ok()); // letters and numbers
        assert!(AzureStorageAccountBlobContainerName::try_new("a-b-c").is_ok()); // valid hyphens
        assert!(AzureStorageAccountBlobContainerName::try_new("test-container-1").is_ok()); // realistic name
        assert!(AzureStorageAccountBlobContainerName::try_new("1test").is_ok()); // starts with number
        assert!(AzureStorageAccountBlobContainerName::try_new("a".repeat(63)).is_ok()); // maximum length

        // Invalid: too short (less than 3 characters)
        assert!(AzureStorageAccountBlobContainerName::try_new("").is_err());
        assert!(AzureStorageAccountBlobContainerName::try_new("a").is_err());
        assert!(AzureStorageAccountBlobContainerName::try_new("ab").is_err());

        // Invalid: too long (more than 63 characters)
        assert!(AzureStorageAccountBlobContainerName::try_new("a".repeat(64)).is_err());

        // Invalid: starts with hyphen
        assert!(AzureStorageAccountBlobContainerName::try_new("-abc").is_err());
        assert!(AzureStorageAccountBlobContainerName::try_new("-123").is_err());

        // Invalid: consecutive hyphens
        assert!(AzureStorageAccountBlobContainerName::try_new("a--b").is_err());
        assert!(AzureStorageAccountBlobContainerName::try_new("test--container").is_err());
        assert!(AzureStorageAccountBlobContainerName::try_new("a---b").is_err());

        // Invalid: uppercase letters
        assert!(AzureStorageAccountBlobContainerName::try_new("JEOFF").is_err());
        assert!(AzureStorageAccountBlobContainerName::try_new("caPital").is_err());
        assert!(AzureStorageAccountBlobContainerName::try_new("Test").is_err());
        assert!(AzureStorageAccountBlobContainerName::try_new("testA").is_err());

        // Invalid: special characters
        assert!(AzureStorageAccountBlobContainerName::try_new("hi+hi").is_err());
        assert!(AzureStorageAccountBlobContainerName::try_new("test_container").is_err());
        assert!(AzureStorageAccountBlobContainerName::try_new("test.container").is_err());
        assert!(AzureStorageAccountBlobContainerName::try_new("test@container").is_err());
        assert!(AzureStorageAccountBlobContainerName::try_new("test container").is_err()); // space

        Ok(())
    }

    #[test]
    fn supports_documented_special_names_without_weakening_ordinary_names() -> eyre::Result<()> {
        for value in ["$root", "$web", "$logs", "$blobchangefeed"] {
            let name = AzureStorageAccountBlobContainerName::try_new(value)?;
            assert_eq!(name.to_string(), value);
            let encoded = facet_json::to_string(&name)?;
            assert_eq!(
                facet_json::from_str::<AzureStorageAccountBlobContainerName>(&encoded)?,
                name
            );
        }
        for value in ["$other", "$ROOT", "abc-", "a--b"] {
            assert!(AzureStorageAccountBlobContainerName::try_new(value).is_err());
            let encoded = facet_json::to_string(&value)?;
            assert!(
                facet_json::from_str::<AzureStorageAccountBlobContainerName>(&encoded).is_err()
            );
        }
        Ok(())
    }

    #[test]
    #[ignore]
    pub fn preview_failure() -> eyre::Result<()> {
        AzureStorageAccountBlobContainerName::try_new("abc123B321")?; // Should fail due to uppercase 'B'
        Ok(())
    }

    #[test]
    pub fn fuzz() -> eyre::Result<()> {
        for _ in 0..100 {
            let mut raw = [0u8; 64];
            rand::rng().fill(&mut raw);
            let mut un = Unstructured::new(&raw);
            let name = AzureStorageAccountBlobContainerName::arbitrary(&mut un)?;
            assert!(name.validate_slug().is_ok());
        }
        Ok(())
    }
}
