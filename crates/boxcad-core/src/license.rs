//! Licenses and the trial.
//!
//! A license is a short signed note saying who bought Box CAD and until what
//! date their purchase includes updates. The app checks the signature itself,
//! with no network, against a public key built into it. A license never
//! expires: it unlocks every version released on or before its update date,
//! for good.
//!
//! Without a license the app runs as a trial with everything working for
//! [`TRIAL_DAYS`] days. After that it still opens and saves designs, but does
//! not export.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as BASE64;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// How long the trial lasts.
pub const TRIAL_DAYS: i64 = 14;
/// What every license key starts with. The digit is the key format's version.
pub const KEY_PREFIX: &str = "BOXCAD1-";
/// The name this product goes by inside a license.
pub const PRODUCT: &str = "boxcad";

/// The public halves of the keys licenses are signed with, in URL-safe base64.
/// A license signed by any of them is accepted, so the signing key can be
/// replaced without stranding earlier buyers. The private halves are Terry's
/// alone and are never in this repository.
pub const PUBLIC_KEYS: &[&str] = &[
    // Created by Terry on November 28, 2026.
    "GqFM3XrCI6ZeSQazmvecEFh9MIdGuBpP0IaqhjDKr5I",
];

/// The day this version of the app was released, which `scripts/bump.sh`
/// writes whenever the version changes.
pub fn release_date() -> Date {
    include_str!("../RELEASE_DATE")
        .trim()
        .parse()
        .expect("RELEASE_DATE holds a date as YYYY-MM-DD")
}

/// A calendar day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Date {
    /// Today, by the computer's clock, in UTC.
    pub fn today() -> Self {
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        Date::from_day_number(seconds.div_euclid(86_400))
    }

    /// Days since January 1, 1970.
    pub fn day_number(self) -> i64 {
        // Count from March, so that a leap day falls at the end of the year.
        let year = i64::from(self.year) - i64::from(self.month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year.rem_euclid(400);
        let month_from_march = (i64::from(self.month) + 9) % 12;
        let day_of_year = (153 * month_from_march + 2) / 5 + i64::from(self.day) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }

    pub fn from_day_number(number: i64) -> Self {
        let shifted = number + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_from_march = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
        let month = if month_from_march < 10 {
            month_from_march + 3
        } else {
            month_from_march - 9
        };
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        Date {
            year: year as i32,
            month: month as u32,
            day: day as u32,
        }
    }

    /// Whole days from `earlier` to this date; negative if this one is first.
    pub fn days_since(self, earlier: Date) -> i64 {
        self.day_number() - earlier.day_number()
    }
}

impl std::str::FromStr for Date {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let mut parts = text.split('-');
        let year: i32 = parts
            .next()
            .filter(|p| p.len() == 4)
            .and_then(|p| p.parse().ok())
            .ok_or(())?;
        let month: u32 = parts
            .next()
            .filter(|p| p.len() == 2)
            .and_then(|p| p.parse().ok())
            .ok_or(())?;
        let day: u32 = parts
            .next()
            .filter(|p| p.len() == 2)
            .and_then(|p| p.parse().ok())
            .ok_or(())?;
        let date = Date { year, month, day };
        // A date that does not survive a round trip, such as February 30, is not one.
        (parts.next().is_none() && Date::from_day_number(date.day_number()) == date)
            .then_some(date)
            .ok_or(())
    }
}

impl std::fmt::Display for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl Serialize for Date {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Date {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(|()| {
            serde::de::Error::custom(format!("\"{text}\" is not a date as YYYY-MM-DD"))
        })
    }
}

/// What a license says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct License {
    /// The products it covers. One covering Box CAD names [`PRODUCT`]; a bundle names more.
    pub products: Vec<String>,
    /// Who it was issued to.
    pub name: String,
    pub email: String,
    /// The last day whose releases this license unlocks.
    pub updates_until: Date,
    /// The seller's reference for the purchase.
    #[serde(default)]
    pub order: String,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum LicenseError {
    #[error("That is not a Box CAD license key")]
    NotAKey,
    #[error("That license key is not valid. Check that all of it was copied")]
    BadSignature,
    #[error("That license is for a different product")]
    WrongProduct,
}

impl License {
    /// The exact bytes a license's signature covers.
    pub fn signed_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("a license is plain data")
    }

    /// Put a license and its signature together as the key a buyer pastes in.
    /// Signing happens outside the core, with the private key.
    pub fn to_key(&self, signature: &[u8; 64]) -> String {
        format!(
            "{KEY_PREFIX}{}.{}",
            BASE64.encode(self.signed_bytes()),
            BASE64.encode(signature)
        )
    }

    /// Read a license key and check it was signed by one of `public_keys`.
    /// Spaces and line breaks in the key are ignored, since keys get wrapped in email.
    pub fn from_key(key: &str, public_keys: &[&str]) -> Result<License, LicenseError> {
        let key: String = key.chars().filter(|c| !c.is_whitespace()).collect();
        let body = key.strip_prefix(KEY_PREFIX).ok_or(LicenseError::NotAKey)?;
        let (payload, signature) = body.split_once('.').ok_or(LicenseError::NotAKey)?;
        let payload = BASE64.decode(payload).map_err(|_| LicenseError::NotAKey)?;
        let signature = BASE64
            .decode(signature)
            .map_err(|_| LicenseError::NotAKey)?;
        let signature = Signature::from_slice(&signature).map_err(|_| LicenseError::NotAKey)?;

        let signed = public_keys.iter().any(|public| {
            BASE64
                .decode(public)
                .ok()
                .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok())
                .and_then(|bytes| VerifyingKey::from_bytes(&bytes).ok())
                .is_some_and(|public| public.verify(&payload, &signature).is_ok())
        });
        if !signed {
            return Err(LicenseError::BadSignature);
        }
        // Only now is the payload trusted enough to read.
        let license: License =
            serde_json::from_slice(&payload).map_err(|_| LicenseError::NotAKey)?;
        if !license.products.iter().any(|p| p == PRODUCT) {
            return Err(LicenseError::WrongProduct);
        }
        Ok(license)
    }
}

/// Where the app stands: licensed, in its trial, or past it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Standing {
    /// A license that covers this version.
    Licensed { name: String, updates_until: Date },
    /// No license yet, and the trial has days left.
    Trial { days_left: i64 },
    /// No license, and the trial is over.
    TrialEnded,
    /// A real license, but this version was released after its update date.
    /// `days_left` is what remains of the trial, which still applies.
    NeedsRenewal {
        name: String,
        updates_until: Date,
        released: Date,
        days_left: i64,
    },
}

impl Standing {
    /// Whether exporting is allowed. Everything else always is.
    pub fn may_export(&self) -> bool {
        match self {
            Standing::Licensed { .. } => true,
            Standing::Trial { days_left } | Standing::NeedsRenewal { days_left, .. } => {
                *days_left > 0
            }
            Standing::TrialEnded => false,
        }
    }
}

/// What is remembered between runs: when the app was first used, and the
/// license key if one has been entered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Record {
    first_run: Date,
    #[serde(default)]
    key: Option<String>,
}

/// The app's license and trial, kept in a small file in the app's data folder.
#[derive(Debug, Clone)]
pub struct LicenseStore {
    /// `None` keeps everything in memory, for tests and when no folder can be found.
    file: Option<PathBuf>,
    record: Record,
    public_keys: Vec<String>,
}

impl LicenseStore {
    /// Open the store in `folder`, starting the trial today if this is the first run.
    pub fn open(folder: Option<&Path>, public_keys: &[&str], today: Date) -> Self {
        let file = folder.map(|f| f.join("license.json"));
        let saved = file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|text| serde_json::from_str::<Record>(&text).ok());
        let first_run = saved.is_none();
        let store = LicenseStore {
            file,
            record: saved.unwrap_or(Record {
                first_run: today,
                key: None,
            }),
            public_keys: public_keys.iter().map(|k| (*k).to_owned()).collect(),
        };
        if first_run {
            store.save();
        }
        store
    }

    /// Where the app stands on a given day, for a version released on `released`.
    pub fn standing(&self, today: Date, released: Date) -> Standing {
        // A clock set back before the first run does not win extra days.
        let used = today.days_since(self.record.first_run).max(0);
        let days_left = (TRIAL_DAYS - used).max(0);
        let keys: Vec<&str> = self.public_keys.iter().map(String::as_str).collect();
        match self
            .record
            .key
            .as_deref()
            .and_then(|key| License::from_key(key, &keys).ok())
        {
            Some(license) if released <= license.updates_until => Standing::Licensed {
                name: license.name,
                updates_until: license.updates_until,
            },
            Some(license) => Standing::NeedsRenewal {
                name: license.name,
                updates_until: license.updates_until,
                released,
                days_left,
            },
            None if days_left > 0 => Standing::Trial { days_left },
            None => Standing::TrialEnded,
        }
    }

    /// Enter a license key. A key that does not check out is refused and
    /// whatever was there before is kept.
    pub fn enter(&mut self, key: &str) -> Result<License, LicenseError> {
        let keys: Vec<&str> = self.public_keys.iter().map(String::as_str).collect();
        let license = License::from_key(key, &keys)?;
        self.record.key = Some(key.chars().filter(|c| !c.is_whitespace()).collect());
        self.save();
        Ok(license)
    }

    /// Forget the license key, for moving it to another computer.
    pub fn remove(&mut self) {
        self.record.key = None;
        self.save();
    }

    /// Write the record. If the folder cannot be written the app carries on:
    /// the worst that happens is the trial is counted from the next run.
    fn save(&self) {
        let Some(file) = &self.file else { return };
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        if let Ok(text) = serde_json::to_string_pretty(&self.record) {
            let _ = std::fs::write(file, text);
        }
    }
}

/// The folder the app keeps its own data in, by each system's convention.
pub fn data_folder() -> Option<PathBuf> {
    const NAME: &str = "app.boxcad.desktop";
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        Some(home()?.join("Library/Application Support").join(NAME))
    } else if cfg!(target_os = "windows") {
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join(NAME))
    } else {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(home()?.join(".local/share")))?;
        Some(base.join(NAME))
    }
}

#[cfg(test)]
pub(crate) mod testing {
    //! Throwaway signing keys for tests. They exist only while a test runs.
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    pub struct Seller {
        key: SigningKey,
    }

    impl Seller {
        pub fn new() -> Self {
            Seller {
                key: SigningKey::generate(&mut rand_core::OsRng),
            }
        }

        pub fn public_key(&self) -> String {
            BASE64.encode(self.key.verifying_key().as_bytes())
        }

        pub fn sell(&self, products: &[&str], updates_until: &str) -> String {
            let license = License {
                products: products.iter().map(|p| (*p).to_owned()).collect(),
                name: "Ada Maker".into(),
                email: "ada@example.com".into(),
                updates_until: updates_until.parse().unwrap(),
                order: "T-1001".into(),
            };
            license.to_key(&self.key.sign(&license.signed_bytes()).to_bytes())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::Seller;
    use super::*;

    fn date(text: &str) -> Date {
        text.parse().unwrap()
    }

    #[test]
    fn dates_count_days_correctly() {
        assert_eq!(date("1970-01-01").day_number(), 0);
        assert_eq!(date("2000-03-01").day_number(), 11_017);
        assert_eq!(date("2026-11-28").days_since(date("2026-11-14")), 14);
        assert_eq!(
            date("2028-03-01").days_since(date("2028-02-28")),
            2,
            "2028 is a leap year"
        );
        assert_eq!(date("2027-03-01").days_since(date("2027-02-28")), 1);
        assert_eq!(date("2027-01-01").days_since(date("2026-12-31")), 1);
        // Every day over more than a century survives the trip there and back.
        for number in -1_000..40_000 {
            let d = Date::from_day_number(number);
            assert_eq!(d.day_number(), number);
            assert_eq!(d.to_string().parse::<Date>(), Ok(d));
        }
        for bad in [
            "2026-02-30",
            "2026-13-01",
            "2026-1-1",
            "28/11/2026",
            "",
            "2026-11-28-01",
        ] {
            assert!(bad.parse::<Date>().is_err(), "{bad}");
        }
        assert!(Date::today() > date("2026-01-01"));
        assert!(release_date() > date("2026-01-01"));
    }

    #[test]
    fn every_built_in_public_key_is_a_real_key() {
        assert!(
            !PUBLIC_KEYS.is_empty(),
            "with no key built in, no license can ever be accepted"
        );
        for key in PUBLIC_KEYS {
            let bytes: [u8; 32] = BASE64
                .decode(key)
                .expect("base64")
                .try_into()
                .expect("32 bytes");
            VerifyingKey::from_bytes(&bytes).expect("a point on the curve");
        }
        // A license from some other seller is still refused by the built-in keys.
        let stranger = Seller::new().sell(&["boxcad"], "2099-01-01");
        assert_eq!(
            License::from_key(&stranger, PUBLIC_KEYS),
            Err(LicenseError::BadSignature)
        );
    }

    #[test]
    fn a_signed_key_is_read_back_and_anything_else_is_refused() {
        let seller = Seller::new();
        let public = seller.public_key();
        let key = seller.sell(&["boxcad"], "2027-11-28");
        assert!(key.starts_with("BOXCAD1-"));

        let license = License::from_key(&key, &[&public]).unwrap();
        assert_eq!(license.name, "Ada Maker");
        assert_eq!(license.updates_until, date("2027-11-28"));

        // Wrapped by an email program.
        let wrapped = format!("  {}\n{}  \n", &key[..40], &key[40..]);
        assert_eq!(License::from_key(&wrapped, &[&public]), Ok(license.clone()));
        // A bundle that includes Box CAD.
        let bundle = seller.sell(&["layercut", "boxcad"], "2027-11-28");
        assert!(License::from_key(&bundle, &[&public]).is_ok());
        // Accepted if any built-in key signed it.
        let other = Seller::new().public_key();
        assert!(License::from_key(&key, &[&other, &public]).is_ok());

        assert_eq!(
            License::from_key(&key, &[&other]),
            Err(LicenseError::BadSignature)
        );
        assert_eq!(
            License::from_key(&key, &[]),
            Err(LicenseError::BadSignature)
        );
        let elsewhere = seller.sell(&["layercut"], "2027-11-28");
        assert_eq!(
            License::from_key(&elsewhere, &[&public]),
            Err(LicenseError::WrongProduct)
        );
        for junk in [
            "",
            "hello",
            "BOXCAD1-",
            "BOXCAD1-abc",
            "BOXCAD1-abc.def",
            "BOXCAD2-abc.def",
        ] {
            assert_eq!(
                License::from_key(junk, &[&public]),
                Err(LicenseError::NotAKey),
                "{junk}"
            );
        }
    }

    #[test]
    fn a_key_changed_by_one_character_is_refused() {
        let seller = Seller::new();
        let public = seller.public_key();
        let key = seller.sell(&["boxcad"], "2027-11-28");
        // Push the update date out by editing the payload and keeping the signature.
        let (payload, signature) = key
            .strip_prefix(KEY_PREFIX)
            .unwrap()
            .split_once('.')
            .unwrap();
        let text = String::from_utf8(BASE64.decode(payload).unwrap()).unwrap();
        let forged = format!(
            "{KEY_PREFIX}{}.{signature}",
            BASE64.encode(text.replace("2027", "2099"))
        );
        assert_eq!(
            License::from_key(&forged, &[&public]),
            Err(LicenseError::BadSignature)
        );
        for at in [KEY_PREFIX.len() + 3, key.len() / 2, key.len() - 3] {
            let mut changed: Vec<char> = key.chars().collect();
            changed[at] = if changed[at] == 'A' { 'B' } else { 'A' };
            let changed: String = changed.into_iter().collect();
            assert!(
                License::from_key(&changed, &[&public]).is_err(),
                "position {at}"
            );
        }
    }

    #[test]
    fn the_trial_runs_fourteen_days_then_ends() {
        let store = LicenseStore::open(None, &[], date("2026-12-01"));
        let released = date("2026-11-28");
        for (today, expected) in [
            ("2026-12-01", Standing::Trial { days_left: 14 }),
            ("2026-12-02", Standing::Trial { days_left: 13 }),
            ("2026-12-14", Standing::Trial { days_left: 1 }),
            ("2026-12-15", Standing::TrialEnded),
            ("2027-06-01", Standing::TrialEnded),
            // Setting the clock back does not add days.
            ("2026-11-01", Standing::Trial { days_left: 14 }),
        ] {
            let standing = store.standing(date(today), released);
            assert_eq!(standing, expected, "{today}");
            assert_eq!(standing.may_export(), expected != Standing::TrialEnded);
        }
    }

    #[test]
    fn a_license_unlocks_every_version_released_by_its_update_date_for_good() {
        let seller = Seller::new();
        let public = seller.public_key();
        let mut store = LicenseStore::open(None, &[&public], date("2026-12-01"));
        store
            .enter(&seller.sell(&["boxcad"], "2027-11-28"))
            .unwrap();

        // Long after the trial, and long after the update date, an old version still works.
        for today in ["2026-12-02", "2027-11-29", "2035-01-01"] {
            for released in ["2026-11-28", "2027-11-28"] {
                let standing = store.standing(date(today), date(released));
                assert!(
                    matches!(standing, Standing::Licensed { .. }),
                    "{today}, released {released}"
                );
                assert!(standing.may_export());
            }
        }
        // A version released after the update date needs a renewal; the trial still counts.
        let newer = date("2027-11-29");
        let standing = store.standing(date("2026-12-05"), newer);
        assert_eq!(
            standing,
            Standing::NeedsRenewal {
                name: "Ada Maker".into(),
                updates_until: date("2027-11-28"),
                released: newer,
                days_left: 10
            }
        );
        assert!(standing.may_export());
        assert!(!store.standing(date("2028-01-01"), newer).may_export());

        store.remove();
        assert_eq!(
            store.standing(date("2026-12-05"), date("2026-11-28")),
            Standing::Trial { days_left: 10 }
        );
    }

    #[test]
    fn a_bad_key_is_refused_and_the_good_one_kept() {
        let seller = Seller::new();
        let public = seller.public_key();
        let mut store = LicenseStore::open(None, &[&public], date("2026-12-01"));
        assert_eq!(store.enter("not a key"), Err(LicenseError::NotAKey));
        store
            .enter(&seller.sell(&["boxcad"], "2027-11-28"))
            .unwrap();
        assert_eq!(
            store.enter(&Seller::new().sell(&["boxcad"], "2099-01-01")),
            Err(LicenseError::BadSignature)
        );
        assert!(matches!(
            store.standing(date("2027-01-01"), date("2026-11-28")),
            Standing::Licensed { .. }
        ));
    }

    #[test]
    fn the_first_run_and_the_key_are_remembered_between_runs() {
        let folder =
            std::env::temp_dir().join(format!("boxcad-license-tests-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let seller = Seller::new();
        let public = seller.public_key();
        let released = date("2026-11-28");

        let first = LicenseStore::open(Some(&folder), &[&public], date("2026-12-01"));
        assert_eq!(
            first.standing(date("2026-12-01"), released),
            Standing::Trial { days_left: 14 }
        );

        // Opened again a week later, the trial has not restarted.
        let mut second = LicenseStore::open(Some(&folder), &[&public], date("2026-12-08"));
        assert_eq!(
            second.standing(date("2026-12-08"), released),
            Standing::Trial { days_left: 7 }
        );
        second
            .enter(&seller.sell(&["boxcad"], "2027-11-28"))
            .unwrap();

        let third = LicenseStore::open(Some(&folder), &[&public], date("2027-03-01"));
        assert!(matches!(
            third.standing(date("2027-03-01"), released),
            Standing::Licensed { .. }
        ));

        // A damaged record starts a fresh trial; the app never refuses to open.
        std::fs::write(folder.join("license.json"), "{ not json").unwrap();
        let fourth = LicenseStore::open(Some(&folder), &[&public], date("2027-03-02"));
        assert_eq!(
            fourth.standing(date("2027-03-02"), released),
            Standing::Trial { days_left: 14 }
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
