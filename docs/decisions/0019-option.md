# ADR 0019: Option in plain words
Proposed 15 Dec 2026; words some/none approved by Jason 16 Dec 2026 night; implemented 0.83.0 (type+constructors+match; stdlib use still later). Words: some(value) / none, type
Option<T>, match exhaustive like Result. first/last/remove
keep Result for now; Option for genuinely optional values.
Implementation slices: type+constructors, match, stdlib use.
