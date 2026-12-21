mod codecs;
mod comparators;
mod converters;
mod generators;
mod text;
mod validators;

pub use codecs::base64_codec::{Base64Alphabet, Base64Error, Base64Kind, Base64Options, convert_base64};
pub use codecs::hex_codec::{HexCase, HexError, HexKind, HexOptions, convert_hex};
pub use codecs::url_codec::{UrlError, UrlKind, UrlMode, UrlOptions, convert_url};
pub use comparators::dir_diff::{
    DirChangeKind, DirDiffError, DirDiffOptions, DirDiffReport, DirEntryDiff, DirEntryKind, DirSide, compare_dirs,
};
pub use comparators::json_diff::{
    JsonChangeKind, JsonDiffError, JsonDiffOptions, JsonDiffReport, JsonDifference, JsonSide, compare_json,
};
pub use comparators::semver_diff::{
    SemverCompareOptions, SemverCompareReport, SemverError, SemverExpectation, SemverKind, SemverRelation,
    SemverReport, SemverSatisfiesOptions, SemverSatisfiesReport, SemverSide, compare_semver,
};
pub use comparators::text_diff::{DiffMode, TextDiffError, TextDiffOptions, diff_text};
pub use converters::doc_converter::{DEFAULT_ROOT_NAME, DocError, DocKind, DocOptions, convert_doc};
pub use converters::timestamp_converter::{
    TimestampError, TimestampInputFormat, TimestampKind, TimestampOptions, TimestampOutputFormat, TimestampUnit,
    TimestampZone, convert_timestamp, parse_timestamp_zone,
};
pub use converters::unit_converter::{
    UnitCategory, UnitError, UnitInfo, UnitKind, UnitOptions, convert_unit, unit_catalog, unit_list,
};
pub use generators::fake_generator::{FakeError, FakeKind, FakeOptions, generate_fake};
pub use generators::id_generator::{
    IdError, IdKind, STANDARD_UUID_NAMESPACES, generate_id, parse_date, parse_namespace_uuid,
};
pub use generators::jwt_generator::{JwtError, JwtOptions, generate_jwt, parse_exp};
pub use generators::key_generator::{KeyError, KeyKind, PasswordOptions, TokenEncoding, TokenOptions, generate_key};
pub use generators::lorem_generator::{
    LoremError, LoremKind, ParagraphOptions, SentenceOptions, WordOptions, generate_lorem,
};
pub use generators::sample_file_generator::{
    JpgOptions, PdfOptions, PngOptions, SampleError, SampleKind, TamperKind, generate_sample_file,
};
pub use text::case_converter::{CaseError, CaseKind, CaseOptions, CaseTarget, convert_case};
pub use text::char_scanner::{
    CharClass, CharacterFinding, TextScanOptions, TextScanReport, character_label, scan_characters,
};
pub use text::html_codec::{HtmlError, HtmlKind, HtmlMode, HtmlOptions, convert_html};
pub use text::text_stats::{TextStatsOptions, TextStatsReport, count_text_stats};
pub use text::truncate::{TruncateError, TruncateOptions, TruncatePosition, truncate_text};
pub use text::unicode_codec::{UnicodeError, UnicodeKind, UnicodeOptions, UnicodeStyle, convert_unicode};
pub use validators::card_validator::{CardNetwork, CardOptions, CardReport, validate_card};
pub use validators::email_validator::{EmailDomainKind, EmailMode, EmailOptions, EmailReport, validate_email};
pub use validators::file_type_validator::{
    ALL_KINDS as FILE_TYPE_KINDS, FileConfidence, FileTypeKind, FileTypeOptions, FileTypeReport, detect_file_type,
};
pub use validators::ip_validator::{IpClass, IpMode, IpOptions, IpReport, IpVersion, validate_ip};
pub use validators::password_validator::{
    CrackTimeReport, PasswordReport, PasswordStrength, PasswordStrengthOptions, validate_password,
};
pub use validators::syntax_validator::{SyntaxFormat, SyntaxKind, SyntaxOptions, SyntaxReport, validate_syntax};
pub use validators::url_validator::{UrlHostKind, UrlReport, UrlValidationOptions, validate_url};
pub use validators::uuid_validator::{UuidKind, UuidOptions, UuidReport, UuidVariant, UuidVersion, validate_uuid};
