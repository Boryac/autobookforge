//! Offline publishing catalog. Validates entered identifiers and planned
//! offers; it does not allocate ISBNs, publish listings, or transact.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[path = "distribution_identifiers.rs"]
mod identifiers;
pub use identifiers::{check_edition_identifiers, CandidateIsbnCheck, EditionIdentifierLink, EnteredIsbnFormat, IdentifierReport, IsbnRecordComparison, IDENTIFIER_SNAPSHOT_LIMIT};

pub const DISTRIBUTION_CATALOG_FILE: &str = ".abf-distribution.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublicationFormat {
    Epub,
    Pdf,
    Paperback,
    Hardcover,
    Audiobook,
}

/// Identifiers match the built-in Bookfile channel presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SalesChannel {
    Kdp,
    AppleBooks,
    WechatRead,
    JdRead,
    Dangdang,
    Publisher,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListingStatus {
    Planned,
    Submitted,
    Listed,
    Paused,
    Delisted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Price {
    /// Three uppercase ASCII currency letters. Amount is in that currency's
    /// minor unit (e.g. USD cents, JPY yen); no FX or currency registry here.
    pub currency: String,
    pub minor: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Promotion {
    /// Half-open interval, Unix seconds in UTC: starts_at <= time < ends_at.
    pub starts_at: u64,
    pub ends_at: u64,
    pub minor: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelOffer {
    pub price: Price,
    pub status: ListingStatus,
    #[serde(default)]
    pub promotions: Vec<Promotion>,
}

impl ChannelOffer {
    /// Calculates a planned amount for this offer, irrespective of visibility.
    pub fn price_at(&self, time: u64) -> Price {
        Price {
            currency: self.price.currency.clone(),
            minor: self
                .promotions
                .iter()
                .find(|p| p.starts_at <= time && time < p.ends_at)
                .map_or(self.price.minor, |p| p.minor),
        }
    }

    fn validate(&self) -> Result<(), CatalogError> {
        if self.price.currency.len() != 3
            || !self.price.currency.bytes().all(|b| b.is_ascii_uppercase())
        {
            return Err(CatalogError::Invalid("invalid currency code"));
        }
        let mut windows: Vec<_> = self.promotions.iter().collect();
        windows.sort_by_key(|promo| promo.starts_at);
        let mut previous_end = 0;
        for promo in windows {
            if promo.starts_at >= promo.ends_at
                || promo.starts_at < previous_end
                || promo.minor >= self.price.minor
            {
                return Err(CatalogError::Invalid(
                    "invalid, overlapping, or non-discount promotion",
                ));
            }
            previous_end = promo.ends_at;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditionProduct {
    /// Uppercase SKU; unique in a local catalog.
    pub sku: String,
    pub edition_id: String,
    pub format: PublicationFormat,
    /// When present, normalized ISBN-13 with a valid check digit.
    pub isbn: Option<String>,
    #[serde(default)]
    pub offers: BTreeMap<SalesChannel, ChannelOffer>,
}

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("distribution catalog I/O failed: {0}")]
    Io(#[from] io::Error),
    #[error("invalid distribution catalog JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid distribution catalog: {0}")]
    Invalid(&'static str),
    #[error("duplicate SKU: {0}")]
    DuplicateSku(String),
    #[error("duplicate ISBN: {0}")]
    DuplicateIsbn(String),
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DistributionCatalog {
    products: BTreeMap<String, EditionProduct>,
}

impl DistributionCatalog {
    pub fn load(project_dir: &Path) -> Result<Self, CatalogError> {
        let bytes = match fs::read(project_dir.join(DISTRIBUTION_CATALOG_FILE)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        let catalog: Self = serde_json::from_slice(&bytes)?;
        catalog.validate()?;
        Ok(catalog)
    }

    /// Register as local planning data. Existing SKU entries are not overwritten.
    pub fn add_product(&mut self, mut product: EditionProduct) -> Result<(), CatalogError> {
        if self.products.contains_key(&product.sku) {
            return Err(CatalogError::DuplicateSku(product.sku));
        }
        product.isbn = product.isbn.as_deref().map(normalize_isbn13).transpose()?;
        validate_product(&product)?;
        if let Some(isbn) = &product.isbn {
            if self
                .products
                .values()
                .any(|p| p.isbn.as_ref() == Some(isbn))
            {
                return Err(CatalogError::DuplicateIsbn(isbn.clone()));
            }
        }
        self.products.insert(product.sku.clone(), product);
        Ok(())
    }

    /// Replaces the specified channel's metadata only. Caller supplies locally
    /// observed status; this does not update any remote system.
    pub fn set_offer(
        &mut self,
        sku: &str,
        channel: SalesChannel,
        offer: ChannelOffer,
    ) -> Result<(), CatalogError> {
        offer.validate()?;
        let product = self
            .products
            .get_mut(sku)
            .ok_or(CatalogError::Invalid("unknown SKU"))?;
        product.offers.insert(channel, offer);
        Ok(())
    }

    pub fn product(&self, sku: &str) -> Option<&EditionProduct> {
        self.products.get(sku)
    }
    pub fn products(&self) -> impl Iterator<Item = &EditionProduct> {
        self.products.values()
    }

    /// Absent offer is distinct from Planned, Paused or Delisted.
    pub fn offer(&self, sku: &str, channel: SalesChannel) -> Option<&ChannelOffer> {
        self.product(sku)?.offers.get(&channel)
    }

    pub fn visible_price(&self, sku: &str, channel: SalesChannel, time: u64) -> Option<Price> {
        let offer = self.offer(sku, channel)?;
        (offer.status == ListingStatus::Listed).then(|| offer.price_at(time))
    }

    pub fn save(&self, project_dir: &Path) -> Result<(), CatalogError> {
        self.validate()?;
        let json = serde_json::to_vec_pretty(self)?;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let tmp = project_dir.join(format!(
            "{DISTRIBUTION_CATALOG_FILE}.{}.{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = OpenOptions::new().create_new(true).write(true).open(&tmp)?;
        let written = file.write_all(&json).and_then(|_| file.sync_all());
        drop(file);
        let result =
            written.and_then(|_| fs::rename(&tmp, project_dir.join(DISTRIBUTION_CATALOG_FILE)));
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result.map_err(Into::into)
    }

    fn validate(&self) -> Result<(), CatalogError> {
        let mut identifiers = BTreeSet::new();
        for (sku, product) in &self.products {
            if sku != &product.sku {
                return Err(CatalogError::Invalid("SKU key mismatch"));
            }
            validate_product(product)?;
            if let Some(isbn) = &product.isbn {
                if !identifiers.insert(isbn) {
                    return Err(CatalogError::DuplicateIsbn(isbn.clone()));
                }
            }
        }
        Ok(())
    }
}

fn validate_product(product: &EditionProduct) -> Result<(), CatalogError> {
    let sku = &product.sku;
    if sku.is_empty()
        || sku.len() > 64
        || !sku.as_bytes()[0].is_ascii_alphanumeric()
        || !sku
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        || product.edition_id.trim().is_empty()
    {
        return Err(CatalogError::Invalid("invalid SKU or missing edition ID"));
    }
    if let Some(isbn) = &product.isbn {
        if normalize_isbn13(isbn)? != *isbn {
            return Err(CatalogError::Invalid("noncanonical ISBN"));
        }
    }
    for offer in product.offers.values() {
        offer.validate()?;
    }
    Ok(())
}

/// Catches malformed input and check-digit mistakes, not registry allocation.
pub fn normalize_isbn13(input: &str) -> Result<String, CatalogError> {
    let isbn: String = input.chars().filter(|c| *c != '-' && *c != ' ').collect();
    // 979-0 is the ISMN namespace, not an ISBN namespace.
    if isbn.len() != 13
        || !isbn.bytes().all(|b| b.is_ascii_digit())
        || !(isbn.starts_with("978") || isbn.starts_with("979"))
        || isbn.starts_with("9790")
    {
        return Err(CatalogError::Invalid("expected ISBN-13"));
    }
    let sum: u32 = isbn
        .bytes()
        .enumerate()
        .map(|(i, b)| u32::from(b - b'0') * if i % 2 == 0 { 1 } else { 3 })
        .sum();
    if sum % 10 != 0 {
        return Err(CatalogError::Invalid("invalid ISBN check digit"));
    }
    Ok(isbn)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn product(sku: &str, isbn: &str) -> EditionProduct {
        EditionProduct {
            sku: sku.into(),
            edition_id: "v1".into(),
            format: PublicationFormat::Paperback,
            isbn: Some(isbn.into()),
            offers: Default::default(),
        }
    }

    #[test]
    fn validates_and_normalizes_isbn_and_rejects_duplicates() {
        assert_eq!(
            normalize_isbn13("978-0-306-40615-7").unwrap(),
            "9780306406157"
        );
        assert!(normalize_isbn13("9780306406158").is_err());
        assert!(normalize_isbn13("9790123456785").is_err());
        let mut c = DistributionCatalog::default();
        c.add_product(product("BOOK-PAPER", "978-0-306-40615-7"))
            .unwrap();
        assert!(matches!(
            c.add_product(product("BOOK-PAPER", "9780306406157")),
            Err(CatalogError::DuplicateSku(_))
        ));
        assert!(matches!(
            c.add_product(product("BOOK-EBOOK", "9780306406157")),
            Err(CatalogError::DuplicateIsbn(_))
        ));
    }

    #[test]
    fn tracks_absent_and_listed_offers_and_applies_half_open_promotions() {
        let mut c = DistributionCatalog::default();
        let sku = "BOOK-PAPER";
        c.add_product(product(sku, "9780306406157")).unwrap();
        let mut offer = ChannelOffer {
            price: Price {
                currency: "USD".into(),
                minor: 1099,
            },
            status: ListingStatus::Listed,
            promotions: vec![Promotion {
                starts_at: 100,
                ends_at: 200,
                minor: 899,
            }],
        };
        c.set_offer(sku, SalesChannel::Kdp, offer.clone()).unwrap();
        assert_eq!(
            c.visible_price(sku, SalesChannel::Kdp, 99).unwrap().minor,
            1099
        );
        assert_eq!(
            c.visible_price(sku, SalesChannel::Kdp, 100).unwrap().minor,
            899
        );
        assert_eq!(
            c.visible_price(sku, SalesChannel::Kdp, 200).unwrap().minor,
            1099
        );
        offer.status = ListingStatus::Planned;
        c.set_offer(sku, SalesChannel::Publisher, offer.clone())
            .unwrap();
        assert!(c.offer(sku, SalesChannel::AppleBooks).is_none());
        assert_eq!(
            c.offer(sku, SalesChannel::Publisher).unwrap().status,
            ListingStatus::Planned
        );
        assert!(c.visible_price(sku, SalesChannel::Publisher, 100).is_none());
        offer.promotions.push(Promotion {
            starts_at: 199,
            ends_at: 300,
            minor: 799,
        });
        assert!(c.set_offer(sku, SalesChannel::Kdp, offer).is_err());
        assert_eq!(
            c.visible_price(sku, SalesChannel::Kdp, 199).unwrap().minor,
            899
        );

        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("abf-distribution-{}-{stamp}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        c.save(&dir).unwrap();
        let read = DistributionCatalog::load(&dir).unwrap();
        assert_eq!(read.product(sku), c.product(sku));
        assert_eq!(
            read.visible_price(sku, SalesChannel::Kdp, 150)
                .unwrap()
                .minor,
            899
        );
        fs::remove_file(dir.join(DISTRIBUTION_CATALOG_FILE)).unwrap();
        fs::remove_dir(&dir).unwrap();
    }
}
