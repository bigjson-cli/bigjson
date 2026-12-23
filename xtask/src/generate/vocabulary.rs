//! The tables of values of the recipe, in its order. A table of
//! (value, weight) pairs has weights that add up to 1.

/// (name, the name in e-mail addresses)
pub const PEOPLE: [(&str, &str); 24] = [
    ("Mai Tran", "mai.tran"),
    ("Lucía Fernández", "lucia.fernandez"),
    ("Jonas Weber", "jonas.weber"),
    ("Aisha Bello", "aisha.bello"),
    ("Kenji Watanabe", "kenji.watanabe"),
    ("Priya Nair", "priya.nair"),
    ("Søren Holm", "soren.holm"),
    ("Chloé Martin", "chloe.martin"),
    ("Oleksandr Kovalenko", "o.kovalenko"),
    ("Fatima Zahra", "fatima.zahra"),
    ("Diego Ramos", "diego.ramos"),
    ("Hannah Cohen", "hannah.cohen"),
    ("Nguyễn Minh Anh", "minhanh.nguyen"),
    ("Tomás Silva", "tomas.silva"),
    ("Ingrid Larsen", "ingrid.larsen"),
    ("Yusuf Demir", "yusuf.demir"),
    ("Wei Zhang", "wei.zhang"),
    ("Amelia Clarke", "amelia.clarke"),
    ("Kwame Mensah", "kwame.mensah"),
    ("Zofia Nowak", "zofia.nowak"),
    ("Ravi Patel", "ravi.patel"),
    ("Elena Popescu", "elena.popescu"),
    ("Matteo Ricci", "matteo.ricci"),
    ("Noor Haddad", "noor.haddad"),
];

pub const MAIL_HOSTS: [&str; 4] = [
    "example.com",
    "example.org",
    "mail.example.net",
    "shop.example",
];

pub const TAGS: [&str; 10] = [
    "checkout", "mobile", "web", "beta", "promo", "retry", "cached", "eu", "apac", "internal",
];

pub const SKUS: [&str; 10] = [
    "TS-0142", "MUG-0031", "BAG-2210", "CAP-0077", "LMP-1903", "NBK-0450", "SOX-0018", "CHR-3301",
    "USB-0911", "PEN-0006",
];

/// The product names, in the order of `SKUS`.
pub const PRODUCTS: [&str; 10] = [
    "Linen shirt",
    "Stoneware mug",
    "Canvas backpack",
    "Wool cap",
    "Desk lamp",
    "Dotted notebook",
    "Merino socks",
    "Oak chair",
    "USB-C cable",
    "Gel pen",
];

/// The prices, in the order of `SKUS`.
pub const PRICES: [f64; 10] = [29.9, 14.5, 89.0, 24.0, 64.95, 12.8, 16.0, 349.0, 9.99, 2.4];

/// (city, country, postal code)
pub const PLACES: [(&str, &str, &str); 12] = [
    ("Hà Nội", "VN", "100000"),
    ("Berlin", "DE", "10115"),
    ("São Paulo", "BR", "01310-100"),
    ("Lyon", "FR", "69002"),
    ("Osaka", "JP", "530-0001"),
    ("Lagos", "NG", "101241"),
    ("Austin", "US", "78701"),
    ("Leeds", "GB", "LS1 4DY"),
    ("Kraków", "PL", "31-008"),
    ("Pune", "IN", "411001"),
    ("Bergen", "NO", "5003"),
    ("Toronto", "CA", "M5V 2T6"),
];

/// (code, message)
pub const ERRORS: [(&str, &str); 5] = [
    ("ECONNRESET", "connection reset by peer"),
    ("ETIMEDOUT", "upstream timed out"),
    ("DB_DEADLOCK", "deadlock detected"),
    ("EPOOL", "connection pool exhausted"),
    ("PAYMENT_DECLINED", "payment provider returned 502"),
];

pub const INFO_MESSAGES: [(&str, f64); 4] = [
    ("request completed", 0.72),
    ("cache hit", 0.12),
    ("session refreshed", 0.09),
    ("job finished", 0.07),
];

pub const WARN_MESSAGES: [&str; 5] = [
    "slow query on orders",
    "rate limit nearly reached",
    "timed out waiting for lock, retrying",
    "deprecated client version",
    "retrying upstream call",
];

/// Notes on orders. Each is shorter than 100 characters.
pub const NOTES: [&str; 8] = [
    "Leave with the neighbour at number 12 if nobody answers.",
    "Gift: please do not include the invoice.",
    "Customer asked to combine this with the previous order.",
    "Call before delivery, the bell is broken.",
    "Address checked by phone.",
    "Second delivery attempt after the first one failed.",
    "Refund the shipping cost if this arrives after the weekend.",
    "Fragile items, pack separately.",
];

pub const LEVELS: [(&str, f64); 4] = [
    ("info", 0.914),
    ("warn", 0.054),
    ("error", 0.031),
    ("debug", 0.001),
];

/// The services of requests that are not orders.
pub const SERVICES: [(&str, f64); 5] = [
    ("api", 0.46),
    ("auth", 0.19),
    ("search", 0.17),
    ("worker", 0.1),
    ("billing", 0.08),
];

pub const METHODS: [(&str, f64); 4] = [
    ("GET", 0.68),
    ("POST", 0.22),
    ("PUT", 0.06),
    ("DELETE", 0.04),
];

pub const OK_STATUS: [(i64, f64); 5] = [
    (200, 0.83),
    (201, 0.07),
    (204, 0.05),
    (301, 0.02),
    (404, 0.03),
];

pub const WARN_STATUS: [(i64, f64); 6] = [
    (200, 0.3),
    (429, 0.25),
    (404, 0.15),
    (400, 0.12),
    (401, 0.1),
    (403, 0.08),
];

pub const ERROR_STATUS: [(i64, f64); 3] = [(500, 0.5), (502, 0.27), (503, 0.23)];
