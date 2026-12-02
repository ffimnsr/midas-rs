//! Small deterministic English data sets for the v1 providers.
//!
//! Locale support is explicitly out of scope. The lists are intentionally
//! short: generated data is fake development data, and determinism matters
//! more than variety.

/// Common first names.
pub const FIRST_NAMES: &[&str] = &[
  "alex", "aria", "ben", "cara", "dana", "eli", "faye", "gina", "hugo", "iris", "jack", "kara", "leon",
  "maya", "nina", "omar", "pia", "quinn", "rosa", "sam", "tara", "uma", "vera", "wade",
];

/// Common last names.
pub const LAST_NAMES: &[&str] = &[
  "adams",
  "baker",
  "carter",
  "diaz",
  "evans",
  "foster",
  "garcia",
  "hughes",
  "ivanov",
  "jones",
  "khan",
  "lopez",
  "miller",
  "nelson",
  "owens",
  "patel",
  "quinn",
  "reed",
  "smith",
  "turner",
  "underwood",
  "vega",
  "watson",
  "young",
];

/// Common words used by text, slug, and sentence providers.
pub const WORDS: &[&str] = &[
  "amber", "brisk", "cobalt", "dawn", "ember", "fable", "gale", "harbor", "island", "jasper", "kite",
  "lumen", "meadow", "north", "ocean", "pebble", "quartz", "river", "summit", "tide", "umber", "valley",
  "willow", "yonder",
];

/// Country names paired with ISO alpha-2 codes.
pub const COUNTRIES: &[(&str, &str)] = &[
  ("Argentina", "AR"),
  ("Australia", "AU"),
  ("Brazil", "BR"),
  ("Canada", "CA"),
  ("Chile", "CL"),
  ("Denmark", "DK"),
  ("Egypt", "EG"),
  ("Finland", "FI"),
  ("France", "FR"),
  ("Germany", "DE"),
  ("India", "IN"),
  ("Ireland", "IE"),
  ("Italy", "IT"),
  ("Japan", "JP"),
  ("Kenya", "KE"),
  ("Mexico", "MX"),
  ("Netherlands", "NL"),
  ("New Zealand", "NZ"),
  ("Norway", "NO"),
  ("Poland", "PL"),
  ("Portugal", "PT"),
  ("Singapore", "SG"),
  ("Spain", "ES"),
  ("Sweden", "SE"),
  ("Switzerland", "CH"),
  ("United Kingdom", "GB"),
  ("United States", "US"),
];

/// Cities used by the city provider.
pub const CITIES: &[&str] = &[
  "Amsterdam",
  "Auckland",
  "Berlin",
  "Chicago",
  "Copenhagen",
  "Dublin",
  "Helsinki",
  "Lisbon",
  "London",
  "Madrid",
  "Melbourne",
  "Montreal",
  "Oslo",
  "Paris",
  "Prague",
  "Seattle",
  "Singapore",
  "Stockholm",
  "Sydney",
  "Tokyo",
  "Toronto",
  "Vienna",
  "Warsaw",
  "Zurich",
];

/// Company names used by the company provider.
pub const COMPANIES: &[&str] = &[
  "Acme Labs",
  "Blue Harbor",
  "Cobalt Works",
  "Driftwood",
  "Ember Studio",
  "Fable Systems",
  "Granite Peak",
  "Harborline",
  "Ironwood",
  "Juniper Co",
  "Kestrel Group",
  "Lumen Supply",
  "Meadow & Co",
  "Northwind",
  "Ocean Gate",
  "Pebble Works",
  "Quartz Digital",
  "Riverstone",
  "Summit Labs",
  "Tidewater",
  "Umber Fields",
  "Valley Forge",
  "Willow Tree",
  "Yonder Media",
];

/// Job titles used by the job title provider.
pub const JOB_TITLES: &[&str] = &[
  "Account Manager",
  "Backend Engineer",
  "Data Analyst",
  "Designer",
  "DevOps Engineer",
  "Engineering Manager",
  "Frontend Engineer",
  "Product Manager",
  "QA Engineer",
  "Researcher",
  "Sales Lead",
  "Site Reliability Engineer",
  "Support Specialist",
  "Technical Writer",
];

/// Street names used by the address provider.
pub const STREETS: &[&str] = &[
  "Amber Lane",
  "Brisk Street",
  "Cobalt Avenue",
  "Dawn Road",
  "Ember Way",
  "Fable Court",
  "Gale Drive",
  "Harbor Street",
  "Island Road",
  "Jasper Lane",
  "Kite Avenue",
  "Lumen Way",
  "Meadow Road",
  "North Street",
  "Ocean Drive",
  "Pebble Lane",
  "Quartz Court",
  "River Road",
];
