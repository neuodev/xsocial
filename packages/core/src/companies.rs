//! The companies an org follows, one per LinkedIn company page, and the leads who work there: the
//! one form a company page is stored in, so the desktop, the extension's pages and the API
//! recognise the same company pasted in different ways as one, and what HarvestAPI's company
//! actor tells of it ([`Details`]), as the desktop sends it and the API stores it.

use serde::{Deserialize, Serialize};
use url::Url;

use crate::leads::{canonical_slug, is_linkedin};

/// A company's page in the one form we store it in, `https://www.linkedin.com/company/<slug>`,
/// from its page or any of its subpages (its people, its posts, its jobs), so the same company
/// pasted in different ways is recognised as one. `None` for anything that is not a company's
/// page: a person's profile, a school, a showcase page.
///
/// | input                                                  | result                                      |
/// | ------------------------------------------------------ | ------------------------------------------- |
/// | `https://www.linkedin.com/company/neuodev/`            | `https://www.linkedin.com/company/neuodev`  |
/// | `linkedin.com/company/NeuoDev/people/?facet=x`         | `https://www.linkedin.com/company/neuodev`  |
/// | `https://eg.linkedin.com/company/1035/posts/`          | `https://www.linkedin.com/company/1035`     |
/// | `https://www.linkedin.com/in/jane-doe`                 | `None`: a person, not a company             |
/// | `https://www.linkedin.com/school/cairo-university`     | `None`                                      |
/// | `https://example.com/company/neuodev`, `acme`, empty   | `None`                                      |
pub fn canonical_url(input: &str) -> Option<String> {
    let text = input.trim();

    // A pasted page often has no scheme ("linkedin.com/company/acme"); Url needs one.
    let lower = text.to_ascii_lowercase();
    let has_scheme = lower.starts_with("http://") || lower.starts_with("https://");
    let with_scheme = if has_scheme {
        text.to_string()
    } else {
        format!("https://{text}")
    };
    let url = Url::parse(&with_scheme).ok()?;
    if !is_linkedin(url.host_str()?) {
        return None;
    }

    // "/company/neuodev/people/" → "company", "neuodev", "people": the slug is the second.
    let mut segments = url.path_segments()?.filter(|segment| !segment.is_empty());
    if segments.next()? != "company" {
        return None;
    }
    let slug = canonical_slug(segments.next()?)?;
    Some(format!("https://www.linkedin.com/company/{slug}"))
}

/// The page LinkedIn gives a company by its numeric id, which opens the same page as its slug:
/// a company added as `…/company/1035` is the one HarvestAPI later names `microsoft`, id `1035`.
///
///   page_of_id("1035") → "https://www.linkedin.com/company/1035"
pub fn page_of_id(id: &str) -> String {
    format!("https://www.linkedin.com/company/{id}")
}

/// What HarvestAPI's company actor (`harvestapi/linkedin-company`) tells of a company, as the
/// desktop reads it from its item and the API stores it: each text trimmed and none blank (see
/// [`Details::cleaned`]), and the lists of its specialities and industries in LinkedIn's order.
///
/// ```json
/// { "linkedinId": "1035", "name": "Microsoft", "tagline": "Every person, every org…",
///   "description": "…", "website": "https://news.microsoft.com/", "logoUrl": "https://…",
///   "industries": ["Software Development"], "specialities": ["Business Software"],
///   "employeeCount": 228000, "employeeRange": "10001+", "followerCount": 25000000,
///   "foundedYear": 1975, "headquarters": "Redmond, Washington, US", "companyType": "Public Company",
///   "phone": null }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Details {
    /// LinkedIn's numeric id of it, as text: "1035".
    pub linkedin_id: Option<String>,
    pub name: Option<String>,
    /// The one line under its name.
    pub tagline: Option<String>,
    /// Its "About".
    pub description: Option<String>,
    pub website: Option<String>,
    pub logo_url: Option<String>,
    #[serde(default)]
    pub industries: Vec<String>,
    #[serde(default)]
    pub specialities: Vec<String>,
    /// How many members LinkedIn counts as working there.
    pub employee_count: Option<i64>,
    /// The size it declares: "51-200", "10001+".
    pub employee_range: Option<String>,
    pub follower_count: Option<i64>,
    pub founded_year: Option<i64>,
    /// Where its headquarters are, as one line: "Redmond, Washington, US".
    pub headquarters: Option<String>,
    /// "Public Company", "Privately Held", "Self-Employed", …
    pub company_type: Option<String>,
    pub phone: Option<String>,
}

impl Details {
    /// Them as stored: each text trimmed, a blank one as none, blank list entries left out, and
    /// a count below zero as none.
    ///
    /// | given                               | cleaned                    |
    /// | ----------------------------------- | -------------------------- |
    /// | `name: " Acme "`                    | `name: "Acme"`             |
    /// | `tagline: "  "`                     | `tagline: None`            |
    /// | `industries: ["Software", " "]`     | `industries: ["Software"]` |
    /// | `employeeCount: -1`                 | `employeeCount: None`      |
    pub fn cleaned(self) -> Details {
        Details {
            linkedin_id: text(self.linkedin_id),
            name: text(self.name),
            tagline: text(self.tagline),
            description: text(self.description),
            website: text(self.website),
            logo_url: text(self.logo_url),
            industries: texts(self.industries),
            specialities: texts(self.specialities),
            employee_count: count(self.employee_count),
            employee_range: text(self.employee_range),
            follower_count: count(self.follower_count),
            founded_year: count(self.founded_year),
            headquarters: text(self.headquarters),
            company_type: text(self.company_type),
            phone: text(self.phone),
        }
    }
}

/// A text trimmed, none when blank: `" Acme "` → `"Acme"`, `"  "` → none.
fn text(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Each text trimmed, the blank ones left out: `["a ", " ", "b"]` → `["a", "b"]`.
fn texts(values: Vec<String>) -> Vec<String> {
    values
        .into_iter()
        .filter_map(|value| text(Some(value)))
        .collect()
}

/// A count, none below zero: `12` → `12`, `-1` → none.
fn count(value: Option<i64>) -> Option<i64> {
    value.filter(|value| *value >= 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalises_company_pages_and_their_subpages() {
        let cases = [
            ("https://www.linkedin.com/company/neuodev", "neuodev"),
            ("https://www.linkedin.com/company/neuodev/", "neuodev"),
            ("linkedin.com/company/NeuoDev/people/?facet=x", "neuodev"),
            ("https://eg.linkedin.com/company/1035/posts/", "1035"),
            ("HTTPS://LinkedIn.com/company/acme#about", "acme"),
            ("https://www.linkedin.com/company/%d8%a3", "%D8%A3"),
        ];
        for (input, slug) in cases {
            let expected = format!("https://www.linkedin.com/company/{slug}");
            assert_eq!(canonical_url(input), Some(expected), "{input}");
        }
    }

    #[test]
    fn rejects_anything_but_a_company_page() {
        let cases = [
            "https://www.linkedin.com/in/jane-doe",
            "https://www.linkedin.com/company/",
            "https://www.linkedin.com/school/cairo-university",
            "https://www.linkedin.com/showcase/acme-cloud",
            "https://example.com/company/neuodev",
            "https://linkedin.com.evil.io/company/neuodev",
            "https://www.linkedin.com/company/%FF",
            "acme",
            "",
        ];
        for input in cases {
            assert_eq!(canonical_url(input), None, "{input}");
        }
    }

    #[test]
    fn names_the_page_of_a_numeric_id() {
        assert_eq!(page_of_id("1035"), "https://www.linkedin.com/company/1035");
    }

    #[test]
    fn cleans_what_harvestapi_told() {
        let given = Details {
            name: Some(" Acme ".into()),
            tagline: Some("  ".into()),
            industries: vec!["Software".into(), " ".into()],
            employee_count: Some(-1),
            follower_count: Some(12),
            ..Details::default()
        };

        let cleaned = given.cleaned();

        assert_eq!(cleaned.name.as_deref(), Some("Acme"));
        assert_eq!(cleaned.tagline, None);
        assert_eq!(cleaned.industries, ["Software"]);
        assert_eq!(cleaned.employee_count, None);
        assert_eq!(cleaned.follower_count, Some(12));
    }

    #[test]
    fn reads_the_details_as_the_desktop_sends_them() {
        let details: Details = serde_json::from_value(serde_json::json!({
            "linkedinId": "1035", "name": "Microsoft", "employeeRange": "10001+",
        }))
        .unwrap();

        assert_eq!(details.linkedin_id.as_deref(), Some("1035"));
        assert!(details.industries.is_empty(), "a missing list is empty");
        assert!(
            serde_json::from_value::<Details>(serde_json::json!({ "nope": 1 })).is_err(),
            "an unknown field is refused"
        );
    }
}
