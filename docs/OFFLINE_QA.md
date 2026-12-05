# Offline Python QA

Run from a clean checkout with Python 3.12 (CI) or the locally qualified
Python 3.13.5, Git and a C compiler available as cc. No hardware or live
target access is needed. The compiler builds only the existing sanitized
shared decoder corpus fixture. The Python tools use the standard library.

    python3 tools/run_offline_qa.py
    python3 tools/run_offline_qa.py --output-root /path/to/private/evidence
    python3 tools/run_offline_qa.py --verify /path/to/private/evidence/offline-qa-RUN

The root must be owner-private on POSIX. The runner creates a unique run
directory, does not overwrite evidence, and returns 0 only if all
commands, exact source audit and complete nonempty JUnit suite pass,
no tests skipped, and source checkout is clean. Exit 1 is failed or
incomplete execution, 2 is invalid CLI options. Help checks use fixed
commands. A compiler failure/skip is not PASS. The runner bounds
subprocess execution; it is not a native build or hardware qualification.

Required evidence inventory (schema 1):
- source-toolchain.json: Git commit/tree, dirty flag, Python, platform,
  C compiler version, stdlib dependency scope, native/hardware NOT_RUN.
- code-audit.json: exact empty-baseline source gate.
- python-results.xml: per-case JUnit with safe status and duration only.
- summary.json: UTC, exact revision, commands, status, exit codes, counts.
- manifest.json: independent required inventory of the preceding four
  documents, size and SHA-256. The manifest cannot hash itself.

The verifier reopens the exact required set, rejects missing/extra entries,
symlinks and hard links, validates schema, unique names, sizes and SHA-256,
and detects per-file identity/metadata changes during reads. A successful
verification is local integrity only: not producer authentication or an
atomic multi-file snapshot. A PASS in summary.json must be accompanied by
successful manifest verification and runner exit 0. Full atomic publication
and Windows filesystem/ACL qualification remain open.

No exception messages, subprocess output or private path in shared
JUnit/summary; failed test case IDs identify how to reproduce locally.
Use python3 -m unittest discover -s tools -p 'test_*.py' -v locally
for detailed investigation. Expected negative test output is not a
suite failure. Do not upload raw local test output or hardware logs.
CI preserves sanitized artifacts with an always() step; publication of
JUnit to a test-report UI, native platform wrappers, stronger artifact
atomicity/mutation validation, Windows ACL qualification and cross-CI
provider qualification remain open. A partial/missing manifest is
incomplete evidence, not PASS. Hashes are not signatures.

## Exact offline case coverage

From the same clean checkout and Python environment used for QA:

    python3 tools/export_offline_qa_catalog.py --output /private/offline-catalog.json
    python3 tools/export_offline_qa_catalog.py --verify-run /private/offline-qa-RUN --output /private/coverage.json

The catalog uses the same unittest discovery pattern and CLI registry as
QA. Discovery imports trusted local test modules but does not run test
bodies. The verifier checks the existing manifest, commit/tree, exact
JUnit case identities, counts and ordered command list. Exit 0 means
catalog or coverage matched, not that the reported tests passed; exit 2
means invalid inputs or output failure. CI additionally requires reported
PASS. The separate coverage report does not change the schema-1 evidence
inventory. Keep output outside the checkout and existing run directory.
Native and physical case coverage, producer authentication and release
admission are not established by this command.

## Native package synthetic CLI catalog

    python3 tools/export_native_package_catalog.py --output /private/native-package-catalog.json

The catalog derives edition-qualified case IDs, expected exit codes,
configured deadlines, source, corpus and package digests from the existing
native package execution registry. The same registry is consumed by the
retained native observation verifier. Twelve cases cover Windows (five),
Universal (three) and High Sierra (four); watchdog exit 124 is intentional.
No execution or results are produced by the exporter. The deadlines are
configured process budgets; the Windows launcher has an additional outer
supervision allowance. This is not the full native unit-test catalog.
Exit 0 indicates successful export, exit 2 invalid input/output. Use a
fresh path. Physical and GUI tests remain separate.

## Windows native console assertion reference

The ordered reference in tests/fixtures/windows-native-assertions-v1.json
comes from actual hosted run 45953603350, job 140354874607, checkout
 aeaf48ef8696260d1e1fcbc35c2dd16fa2f1394c (1028 unique PASS labels,
 zero FAIL). The intentionally empty candidate fixture label retains its
 trailing space. This is a reviewed baseline of observed console assertions,
 not source discovery of every branch. Review any intentional case addition,
 removal, rename or reorder explicitly; do not regenerate merely to pass.

    python tools/verify_windows_assertion_catalog.py --capture native-console.txt --output assertion-review.json

Use a local UTF-8 capture of the dependency-free Windows console suite.
The Windows CI captures stdout from the existing dotnet run, requires exit
0 separately, then checks the ordered labels and exact summary. Only the
aggregate review JSON is retained as an artifact (not the raw capture).
Other output lines are ignored; malformed assertion or summary lines fail
coverage. The reported checkout identifies the verifier's local checkout,
not independently authenticated capture provenance. Exit 0 means matching
reported assertions; exit 2 means invalid evidence or output. No dashboard,
Apple, physical or release qualification is implied.

## Apple native build self-test group reference

The ordered reference in tests/fixtures/apple-native-groups-v1.json records
21 Universal groups from run 45955903257/job 140362193936 and six High
Sierra groups from run 45952170403/job 140350319184 (checkout abbreviation
0a5fc9c as logged). These are emitted group labels, not counts of individual
internal assertions. Build stdout must contain the exact ordered groups
followed by the exact package success marker. CI requires a successful
build pipeline with pipefail separately. The raw capture stays on the
runner; only aggregate JSON is uploaded.

    python3 tools/verify_apple_group_catalog.py --edition universal --capture build.txt --output group-review.json
    python3 tools/verify_apple_group_catalog.py --edition high-sierra --capture build.txt --output group-review.json

Run the verifier from the same checkout where the build was performed;
the final package marker contains that checkout's dist path. Exit 0 means
matching reported groups, exit 2 invalid evidence or output. Later lease,
benchmark and watchdog workflow steps are separate. Native runner group
coverage does not establish actual High Sierra OS, arm64 or physical device
acceptance. Review intentional changes to the observed reference explicitly.

## Windows Dashboard smoke group reference

The reference tests/fixtures/windows-dashboard-groups-v1.json contains
24 ordered PASS labels from native run 45956565055/job 140364303218:
three common groups and seven groups for each of EN/RU/UK. Nine scaling
groups explicitly describe synthetic font/window scale, not real DPI.

    python tools/verify_dashboard_group_catalog.py --capture dashboard.txt --output dashboard-review.json

CI requires the existing smoke process exit 0 separately and compares
all emitted group labels in order. Only aggregate JSON is retained.
No individual assertion count, actual monitor DPI, real keyboard/desktop
acceptance or physical HID qualification is inferred. Exit 0 means
matching reported group coverage, exit 2 invalid evidence or output.
Review any intentional catalog changes explicitly.

## Bounded evidence inventory

The manifest verifier streams the exact five-entry directory inventory,
refuses an unexpected entry immediately, rejects directory reparse points
and checks the inventory again after digest verification. The manifest
must contain exactly four file records. These checks detect observed
inventory changes, not a fully atomic snapshot or adversarial races.

## Complete inventory metadata consistency

The verifier captures the directory and five required entry identities
before reading the manifest, and compares them again after the final
inventory scan. The existing per-file read and digest checks remain.
The two new fixtures modify an already-read evidence file or replace
the already-read manifest with byte-identical content during a later
read; both must be rejected. Schema 1 is unchanged.

This bounds the number of additional lstat calls and detects observed
late mutations, but is not an atomic multi-file snapshot: concurrent
changes between observations, restored metadata, adversarial parent
path races and native ACLs remain outside the guarantee. No producer
authentication or release admission follows from verification.

## Atomic manifest completion marker

The runner now stages the manifest in an exclusive private temporary file
in the same run directory, serializes, flushes and fsyncs it, then creates
the final name via a hard link that cannot replace an existing name.
It removes its temporary name before the existing complete verification.
Filesystems without supported hard links fail closed; no replace fallback.
The final manifest is never intentionally exposed with partial JSON.
A reader racing link/unlink may reject the temporary name or two links;
retry only after the producer exits, not to override a failed run.
A crash may leave a temporary name or a missing manifest; such a directory
is incomplete and must not be admitted. Other evidence files can still
be visible before completion. No parent-directory fsync or power-loss
durability, full atomic multi-file snapshot, Windows ACL or authentication
guarantee is established. Retain the existing schema and exit-code
contract. Tests cover no-replace, partial JSON, link and fsync failure.

## Real offline QA artifact roundtrip (candidate)

In addition to the synthetic two-artifact merge check, the independent
artifact-roundtrip job consumes the actual offline-python-qa upload ID
and digest. It checks exact artifact name, run identity, digest and
expiry via GitHub metadata, downloads by ID with digest mismatch fatal,
and reopens the exact five-file evidence inventory. It accepts only
a flat extraction or a single expected directory wrapper. The same
workflow checkout and pinned Python version verify manifest and exact
source/command/case coverage; reported status must be PASS.
Only the aggregate downloaded coverage observation is retained again.
This checks actual artifact transport, not producer authentication,
a full atomic filesystem snapshot or independent execution of the
reported tests. Parent manifest publication and hosted CI required.

Initial real artifact roundtrip passed on checkout 4390a20 (run
46054285012, job 140693031539). Metadata identifies original QA
artifact 15226435261 and downloaded coverage 15225487642; logs
confirm manifest and exact source coverage. Archive bytes were not
independently downloaded in the review. Parent #342 merged 7605db9
with all five changed blobs matching 1234fc3. Repeat combined
qualification is required. The unchanged #340 field plan is carried
into the same review to avoid another stale-base merge.

## Coverage analysis of verified bytes

Semantic coverage consumes the four bounded documents returned from
manifest verification rather than reopening individual evidence paths.
JUnit counts and identities are derived from the same captured XML.
Directory inventory and observed identities are rechecked after semantic
analysis. This reduces read/verify gaps and binds results to one verified
set of bytes, not an atomic filesystem snapshot or authentication.
The additional retained memory is bounded by four times MAX_EVIDENCE.
The new synthetic regression verifies five reads (manifest plus four
documents) and detects a late summary change. Parent #343 and hosted
qualification required.

The combined real artifact roundtrip #343 merged df678e1 after 3/3
workflows and 4/4 jobs PASS; all five changed blobs match 155c5cb.
Actual downloaded evidence verification passed job 140735357530;
artifact 15230957804 and aggregate 15231207590 (metadata/logs reviewed).
Initial verified-byte #344 passed all five jobs on 9ec3305 including
actual transport job 140735588411. Final integrated-base qualification
is required. Field plan #340 is included exactly and the duplicate
review is closed; all field cases remain NOT_RUN.

## Reported status consistency (candidate)

Coverage matching now requires valid command status/exit-code pairs:
PASS with integer zero, FAIL with integer nonzero, ERROR/TIMEOUT with
null. Boolean exit codes are invalid. JUnit counts must be exact
integers matching the captured XML. A reported PASS requires nonempty
successful tests, no failures/errors/skips, all commands passing and
a passing zero-debt audit with empty findings/new/resolved lists.
An honestly reported complete FAIL may still match coverage; the CI
gate continues to require reported PASS separately. This detects
contradictory content, not fabricated evidence or producer identity.
Hosted qualification pending.

Verified-byte coverage #344 merged 9498fbd after 4 workflows / 5 jobs
PASS; all six changed blobs match 1ed7680. Real artifact roundtrip
job 140825516207 passed. Initial status consistency #345 passed
3 workflows / 4 jobs on 158b2e5, including job 140825694845.
Final integrated-base qualification required.

## Evidence root validation (candidate)

Before creating a fresh run, the writer validates the final root entry
using lstat, rejecting non-directories, zero inode and Windows reparse
points. POSIX additionally requires the effective user's ownership and
no group/other permission bits. After unique child creation, it rechecks
the root device/inode and validates the child using the same rules.
It never changes permissions on an existing directory. Three synthetic
regressions cover unsafe directory types, public POSIX permissions and
observed parent replacement. These are final-component observations,
not a race-free directory descriptor traversal or an ACL review.
Ancestor paths and effective Windows DACLs must be trusted separately.
An interrupted or refused creation can leave a new incomplete directory;
do not treat it as completed evidence. Hosted qualification pending.

Status consistency #345 merged 664d097 after 3 workflows / 4 jobs
PASS, all five changed blobs matching 7ac3bb5. Initial root validation
#346 passed 4 workflows / 5 jobs on 53eefa1, including 21 targeted
tests on Windows and HA and real roundtrip job 140829455636.
Final integrated-base qualification pending.

## Interrupted publication recovery (candidate)

A synthetic child process runs the actual manifest publisher and exits
with code 73 immediately before or immediately after the atomic
no-replace link. The temporary manifest remains in both scenarios.
Before link there is no final manifest; after link two names refer to
the same inode. The strict verifier must reject both directories and
leave their inventories unchanged. A new unique sibling run must
publish and verify normally. No incomplete evidence is repaired,
deleted or promoted. The test has a 15-second subprocess timeout.
This qualifies process interruption only, not storage power-loss
durability or recovery from arbitrary filesystem corruption.

Private root validation #346 merged e3c1ee7 after all five jobs
passed on a2534f1; all five changed blobs match. Initial process
interruption #348 passed all four jobs on 07c107e, including Windows
22 targeted tests and actual artifact roundtrip 140831620517.
Final integrated-base qualification required.

## Windows DACL observation and scoped hosted regression

#347 v1 initially failed at setup because Python 3.12.16 was unavailable
for Windows Server 2025 (job 140830774483); Windows pin 3.13.17 fixed it.
Initial v1 native job 140831370156 passed on e3771ee. V2 initially had
a PowerShell parser failure (job 140832237669 on 3aff12a); corrected
fixture and separate parser preflight passed on eb4b858, job
140832905724. The v2 aggregate showed fresh root/run protected,
all seven fresh entries canonical, three ACEs each, no selected broad
allow/read/write ACEs. The five files inherited three rules. Owners
were ADMINISTRATORS. Existing synthetic root with explicit inheritable
Everyone read retained that ACE before/after the producer; its fresh
run was protected, and all six new objects had zero selected broad
allow ACEs. Positive explicit Everyone read control passed.

On the integrated recovery baseline (#348 merged 8ae7b00, all four
changed blobs match 04ccafc), the v3 fixture treats these scoped
fresh-evidence properties as hosted regression requirements: canonical
DACL, zero selected broad allow ACEs, owner in RUNNER/ADMINISTRATORS/
SYSTEM, protected fresh root and both fresh runs. It observes existing
root rather than requiring that root to be private. The fixture retains
positive controls and emits only aggregate fields. It does not enforce
a runtime Windows DACL policy.

Operators must use a trusted, dedicated local evidence root and
review parent permissions separately; never assume a protected child
prevents a user with parent deletion/rename rights from disrupting it.
Do not automatically modify permissions on existing directories.
Hosted findings do not establish effective access, arbitrary Windows
versions/filesystems, real user-profile ACLs, ancestor race resistance
or power-loss durability. Repeat CI pending.

#349 merged 6bedf53 after 3 workflows / 5 jobs PASS on 6670a40,
all five changed blobs matching. ACL v3 job 140833872747 passed the
scoped fresh-evidence contract. Actual artifact roundtrip
140833961443 passed; Windows 22 targeted tests. Duplicate #347 closed.
All ten scoped ENG-16 increments are integrated, not a claim of
effective access, authentication or power-loss durability.

## Strict evidence JSON decoding (candidate)

Manifest and semantic source/summary/audit JSON now use a shared
bounded object decoder. Duplicate decoded keys (including nested or
escaped aliases), nonstandard NaN/Infinity literals, nonobject roots
and parser recursion errors are refused. This prevents last-key-wins
interpretations despite matching file digests. It is not a complete
schema, finite-number validation or authentication. Three synthetic
regression methods include matching-hash ambiguous documents.
Hosted qualification pending.

Initial #350 on 67fd789 failed offline QA, Windows and HA. Windows
job 140859682830 showed that Python 3.13.17 accepted the 2000-level
array instead of raising RecursionError. Apple and ACL jobs passed;
artifact roundtrip skipped. The corrected decoder requires UTF-8
and applies an explicit 64-container depth bound (root included)
before decoding. Quoted and escaped delimiters do not count;
unmatched closing delimiters are rejected. The JSON decoder still
validates grammar. Boundary, escape and invalid UTF-8 regressions
were added; repeated hosted qualification is required.

## JUnit structure validation (candidate)

The scoped offline producer emits one testsuite with direct testcase
children. The reader rejects unexpected suite children and nested
result elements rather than silently ignoring them. Required counters
must exactly match canonical decimal counts; missing or noncanonical
values are rejected. Malformed XML becomes a controlled ValueError,
and the byte cap also applies to the captured-byte entrypoint.
The regression includes hidden nested suites, unknown elements,
missing counts, leading zero/plus sign, malformed XML and nested
failure content. This is not a general third-party JUnit importer.
Hosted qualification pending.

Strict JSON #350 merged 688a4e5 after 4 workflows / 6 jobs PASS
on 61e972a; eight changed blobs match, Windows/HA 25 targeted tests,
real artifact roundtrip 140860717544. Initial JUnit #351 passed
all six jobs on 87743cc, Windows/HA 26 targeted tests and actual
roundtrip 140860916064. Final integrated-base qualification pending.

## Restricted JUnit XML parsing (candidate)

The offline producer emits UTF-8 XML without DTDs, entity declarations,
comments or CDATA. Both count and coverage readers now use the same
bounded parser and reject raw markup declaration tokens and NUL after
UTF-8 decoding, before building the XML tree. Standard escaped text
remains valid. The synthetic regression covers declared entities,
DOCTYPE, comments, CDATA, UTF-16 and invalid UTF-8, with an escaped
text control. This is a deliberately restricted producer-specific
format, not a general XML validation or resource-exhaustion guarantee.
Hosted qualification pending.

JUnit structure #351 merged d355758 after all six jobs passed
on bbe1233; five changed blobs match. Windows/HA 26 targeted tests,
actual roundtrip 140862126784. Initial restricted XML #352 passed
all six jobs on d2a5792, Windows/HA 27 targeted tests and actual
roundtrip 140862340153. Final integrated-base qualification pending.

## AULA sleep report input contract (candidate)

The AULA offline analyzer now uses the existing bounded regular-file
reader with a smaller explicit 64 KiB limit. It checks descriptor/path
identity and observed metadata, refuses nonregular, linked and reparse
entries, and bounds the actual read. UTF-8 BOM support and CLI exit
codes are retained. Existing hardlinked reports must be copied to a
fresh regular file for this stricter local input contract. The new
fixture covers the exact cap, directory, hardlink and symlink refusal
(where symlink creation is available). No hardware or complete
filesystem race-resistance claim. Hosted qualification pending.

Restricted XML #352 merged 73e8b55 after all six jobs passed
on 7c1a853; six changed blobs match. Actual artifact roundtrip
140864178226. Initial AULA bounded read #353 passed all six
jobs on 3b13842; actual roundtrip 140864457101. Final integrated
qualification pending.

## AULA summary ambiguity (candidate)

The clipboard analyzer previously used a last-key-wins dictionary and
first cache row, while the extended analyzer used only four initial
measurement rows. Require each of the six required clipboard fields
and the complete cache/status row exactly once. Reject repeated
recognized measurement prefixes after the initial four rows within
the same extended AULA section, stopping at the next section header.
Other section fields and unrelated clipboard notes remain independent.
Two regression methods cover identical/conflicting duplicates and
valid controls. This does not establish device identity, report
authenticity or physical sleep behavior. Hosted qualification pending.

AULA bounded read #353 merged 5221a56 after all six jobs passed
on d4c230c; six changed blobs match. Initial #354 failed common QA
on 3e74500; downloaded artifact 15248149073 matched hosted SHA-256
69312a665a6c272c592c8e9f2087bd2f0c1ecd65e28f0c991ec91f2b540c7edc.
JUnit reported 575 tests, one failure, zero errors/skips:
ExtendedEvidenceTests.test_duplicate_extended_field. The test selected
the heading instead of the fourth measurement row. Corrected fixture
locates the heading and selects the next four rows. Repeat CI pending.

## AULA cache and timestamp semantics (candidate)

Three-state analysis now handles absent last-good value/time before
timestamp arithmetic, reporting NOT OBSERVED when hidden and FAIL
when displayed. A finite positive lifetime is required on parse;
the three-state sleep check uses the documented 24-hour policy
as the existing two-state check does. Unsupported lifetime cannot
establish PASS. Initial fresh samples with nonzero failure count
and no-reply timestamps not later than the last-good timestamp are
rejected. Two synthetic regressions; hosted qualification pending.
No runtime behavior or HID changes.

## AULA comparison context (candidate)

Reject blank app versions in both clipboard and extended summaries.
Require the 24-hour cache lifetime in awake and recovered checkpoints as
well as sleep; an unsupported policy makes comparison NOT OBSERVED,
not a full PASS. Two synthetic test methods, 33 targeted tests and
source audit PASS. No runtime change or device acceptance claim.

## Windows HID comparator bounded input (candidate)

The F7/05 comparator now reuses the identity-checked bounded reader
instead of checking size before an independent unbounded text read.
The 1 MiB limit and UTF-8 BOM support remain. One synthetic test
covers exact cap, directory and hardlink/symlink refusal where
supported. 12 targeted tests and source audit PASS. This is local
input hardening, not proof of HID observations. Hosted CI pending.

## Windows HID terminal marker integrity (candidate)

The comparator rejects duplicate/malformed singleton markers, conflicting
worker outcomes and misplaced terminal markers. Repeated native I/O
operations remain valid; an inconclusive result just before a supervisor
timeout stays a timeout. Two regression methods, 14 targeted tests
and source audit PASS. No proof of device identity or actual telemetry.
Hosted qualification pending.

## Windows HID verified operation chronology (candidate)

Verified reports now require positive enumeration before open, successful
open before transfer, and successful SET F7 before each GET 05 on that
open. A new open invalidates pending SET, and at least one complete pair
must precede the verified result. Reject post-result steps and successful
transfers with nonzero Win32 error. Nonverified classifications remain
unchanged. 15 targeted tests and source audit PASS. This validates log
consistency, not authentic device provenance. Hosted qualification pending.

## Windows HID numeric and UTC framing (candidate)

Validate ordinary diagnostic BEGIN timestamps against UTC ISO format,
including the native seven fractional digits and 3..90s deadline. Reject
non-ASCII or out-of-range native count, Win32 and elapsed fields and
malformed transfer results. Signed Win32 errors remain representable.
The separate one-second synthetic watchdog is not an ordinary capture.
17 comparator tests, 7 related CLI analyzer tests and source audit PASS.
No cross-capture identity or physical timestamp attestation. Hosted CI pending.

## Windows CLI shared evidence framing (candidate)

Both ordinary and experimental summary modes now share the native UTC
BEGIN parser. The CLI analyzer uses the bounded identity-checked reader
with the existing 1 MiB limit and UTF-8 BOM compatibility; redundant
ordinary enumeration validation is removed. JSON schema and explicit
lack of independent verification remain unchanged. The normalized JSON
timestamp retains Python microsecond precision, not native 100 ns precision.
9 CLI, 17 comparator and 8 GET-ID tests PASS; source audit PASS.
No hardware observations. Hosted qualification pending.

## GET-ID experimental evidence framing (candidate)

Standalone GET-ID comparison uses the existing bounded reader and UTC
start parser, rejects ambiguous mode and terminal markers, and requires
the experimental non-telemetry summary before a completed exit. Timeout
remains inconclusive and contradictory success/failure is rejected.
Invalid-file diagnostics no longer echo local paths. Existing report
and exit semantics retained for valid inputs. 10 GET-ID tests and
9 related CLI tests PASS, source audit PASS. Hosted qualification pending.
No physical device identity or telemetry attestation.

## GET-ID native matrix ordering (candidate)

Completed GET-ID matrices must follow the descriptor-first ordering
in ApexProtocolMatrix, including alternate descriptor lengths and
paired report IDs. Probes must follow the single receiver marker;
length and candidate syntax use bounded ASCII digits. Missing probes
or replies remain inconclusive rather than verified telemetry.
12 GET-ID and 9 CLI analyzer tests PASS, source audit PASS.
Hosted qualification pending. No hardware observations or protocol change.

## Shared HID timeout consistency (candidate)

Both diagnostic modes require the emitted supervisor timeout marker
with the same deadline as BEGIN and the no-level-claimed suffix.
Experimental interruptions after the mode marker may omit enumeration
or observations; contradictory enumeration or outcome placement is
rejected. Synthetic fixtures now use the actual native timeout syntax.
13 GET-ID, 18 HID comparator and 9 CLI analyzer tests PASS;
source audit PASS. No physical timeout or provenance attestation.
Hosted qualification pending.

## Python CLI help coverage (candidate)

The 91 root non-test Python entrypoints match the explicit CLI registry.
The runner checks both --help and -h (182 help invocations) with stdin
closed and a ten-second per-command limit, alongside source audit and
unittest. The coverage catalog requires both ordered command identities.
A source-only AST regression detects missing or duplicate registry names.
Six targeted catalog tests and source audit PASS. Successful help exit
is not proof of safe execution, documented operational exit meanings,
all input bounds, or native CLI behavior. Hosted qualification pending.

## Diagnostic CLI process exit contracts (candidate)

Six real Python entrypoints are exercised with closed stdin, a ten-second
per-process timeout and synthetic local inputs. Windows HID and GET-ID
comparators use 0/1/2 for verified or complete, invalid/error and
inconclusive respectively; AULA uses 0/1/2 for PASS, FAIL/invalid and
NOT OBSERVED. Ready-clear uses 0/1/2 for comparison, invalid and
inconclusive; APEX uses 0/1 for parsed or malformed reports. The JSON
CLI returns 0 for a parsed summary even when inconclusive, and 2 for
invalid input. Usage errors return 2 for all six. APEX now prints report
ordinals rather than filenames; ready-clear errors expose exception type
only. The initial filename canary regression failed before remediation;
all five process tests and 27 existing comparison tests pass afterward.
No hardware or release acceptance is inferred. Hosted CI pending.

## APEX and ready-clear shared evidence reader (candidate)

Both comparators use the existing read_evidence implementation with
unchanged 1 MiB limits and UTF-8 BOM decoding. The shared implementation
checks regular single-link input and file identity/metadata before and
after reading. Synthetic reader checks confirmed the previous hardlink
acceptance in both tools and symlink acceptance in ready-clear. New
regressions exercise exact cap and link refusal, alongside the existing
process exit contracts. 12 APEX, 17 ready-clear, 5 process tests and
source audit PASS. No device I/O, independent hardware attestation or
release admission. #366 remains open; candidate integration pending.

## Apple diagnostics shared evidence reader (candidate)

The standalone Apple menu analyzer uses the shared bounded identity-checked
reader with its existing 64 KiB byte cap and UTF-8 BOM handling. A regression
checks exact cap for both menu editions, directory/link rejection and invalid
UTF-8. 9 Apple, 13 normalization and 11 timeline tests PASS; source audit PASS.
No native runtime or protocol change. Hosted qualification pending; #366 and
#367 remain open despite successful hosted checks.

## Diagnostic session archive identity and strict manifest (candidate)

The session ZIP reader reuses the regular single-link identity-checked
file read with an explicit 9 MiB budget. The read_evidence wrapper retains
its 2 MiB ceiling. Existing aggregate, report, manifest and count bounds
are unchanged. Manifest parsing rejects duplicate decoded keys, excessive
nesting and nonstandard constants. New regressions exercise exact archive
cap, QA ceiling, hardlinks, symlinks, directory rejection and replacement
of a file with another same-size file at its final identity check, plus
strict manifest failure reasons. 11 session, 27 QA and 11 timeline tests
PASS; source audit PASS. No ZIP extraction, hardware or release acceptance.
Hosted qualification pending.

Initial full run on f1a06c48 failed (45 import/discovery errors) because
seven direct consumers import unique_object. Restore that compatibility hook
without weakening strict session manifest parsing. Add one regression and
repeat the full suite. The Apple portable C ZIP roundtrip also passes 2/2.

## Session exporter/importer budget parity (candidate)

A portable C fixture calls the production Apple session writer at the
32-report and 64 KiB/report limits, refuses an additional report and
imports the resulting 2 MiB of report text with 31 timeline transitions.
Synthetic deflated ZIP fixtures exercise 32 reports, 8 MiB aggregate and
one-byte/count overflow. Existing Windows native C# checks cover count,
UTF-8 and aggregate limits; they are not executed locally in this stage.
3 Apple and 13 session importer tests PASS; source audit PASS. Native GUI,
physical devices and release admission remain outside the scope.

## Exact diagnostic session annotation tick chronology (candidate)

The manifest reader compares original UTC annotation timestamps using the
validated normalized datetime plus the seventh fractional digit. Adjacent
100 ns ticks are distinct; equal instants with equivalent fractional or
UTC spelling and reversed instants are rejected. Output retains the
existing normalized microsecond added_utc field. Capture ordering and
age comparisons still use normalized timestamps; this stage does not
claim exact sub-microsecond capture ordering or freshness. Regression
coverage includes rollover, invalid dates, non-UTC offsets, Unicode digits
and excess precision. 42 targeted tests and source audit PASS. No native
runtime, hardware or release acceptance. Hosted qualification pending.

## Windows USB sample native tick age (candidate)

The Windows diagnostic normalizer classifies sample age using original UTC
values at 100 ns resolution, preserving the existing microsecond JSON fields.
A future sample one tick later is ineligible; the exact five-minute boundary
remains uncertain, one tick over is expired and one tick under is within
window. Scheduled measurements remain ineligible. The native UTC parser is
shared with session annotation ordering. 14 normalization, 15 session,
11 timeline, 9 Apple diagnostics and 3 Apple archive tests PASS; audit PASS.
Capture chronology and annotation-vs-capture comparisons remain separate.
No native runtime, hardware or release acceptance. Hosted CI pending.

## Exact diagnostic timeline capture chronology (candidate)

Timeline ordering uses validated native capture UTC ticks, not truncated
output timestamps. Distinct adjacent ticks are accepted; exact duplicates
are refused. ZIP CLI and roundtrip verifier request load_session(native=True)
to compare original manifest annotation timestamps with original capture
instants before normalizing public JSON. Default load_session retains its
previous normalized output; callers requiring exact chronology must use
native mode. Distinct sub-microsecond captures can share a normalized
snapshot_utc string, but order is preserved. Synthetic CLI tests cover one
tick before, equal and after capture with unchanged JSON on success.
12 timeline, 16 session, 3 Apple archive and 14 normalization tests PASS;
audit PASS. Sample-relation and AULA age logic remains separate scope.
No native runtime, hardware or release acceptance. Hosted CI pending.

## Exact AULA timeline sample chronology (candidate)

Timeline uses the original extended AULA UTC fields from the validated
section projection. Compare native 100 ns instants for future sample
rejection, fresh/last-good equality and last-good chronology; compute
integer age ticks against the decimal cache lifetime. Distinguish adjacent
AULA sample timestamps without changing the normalized JSON fields.
Synthetic regressions exercise future and mismatched fresh samples,
consecutive ticks and one tick before, at and after the 24-hour cache
limit. 80 targeted tests and audit PASS. Standalone AULA sleep/cache
analyzer and Windows USB sample relations remain separate scope.
No native runtime, hardware or release acceptance. Hosted CI pending.

## Standalone AULA sleep native tick chronology (candidate)

Standalone AULA analysis retains the seventh fractional digit in Summary
without replacing its datetime fields. Awake, sleep and recovered sample
comparisons use exact instant ordering including equivalent timezone offsets.
Cache age uses shared integer 100 ns ticks; the existing 24-hour policy and
PASS/FAIL/NOT OBSERVED contract remain unchanged. Reject malformed ISO
precision and missing/invalid offsets. Two new synthetic tests exercise
adjacent checkpoints, mismatched fresh/last-good timestamps and the exact
cache expiry boundary. 83 targeted tests and source audit PASS. No native
runtime, hardware or release acceptance. Hosted qualification pending.

## Exact Windows USB timeline sample relations (candidate)

Timeline and normalizer share the ordinary-poll scoped typed provenance
parser. Native UTC comparisons distinguish adjacent USB sample ticks,
equivalent instants and future timestamps while keeping normalized JSON
unchanged. Missing or never timestamps remain missing; scheduled or absent
battery evidence is not promoted to a fresh reading. Timestamp syntax is
validated even without a reported percentage. 88 targeted tests and
source audit PASS. No runtime, hardware or release acceptance. Hosted
qualification pending.

## Release review CLI process qualification (candidate)

Real Python subprocess tests use closed stdin and bounded execution. An
inert synthetic installer archive exercises comparison exit 0 for match,
1 for differing asset and 2 for invalid evidence or occupied output. Catalog
export exercises 0/2 and discovery-only semantics. Pinned normalized package
and beta admission reviews reject substituted evidence with exit 2, without
creating review output or checksum directories. Check local path canary
redaction and preserve existing reports. Three regression methods PASS;
source audit PASS. Pinned positive review requires actual matching bytes;
no executable was run, and no physical or release acceptance is inferred.
Hosted qualification pending.

## Pinned .NET PE CLI refusal qualification (candidate)

Two subprocess regression methods cover five PE review tools with inert
synthetic PE headers and a ZIP containing the expected host member name.
All reject unpinned package bytes and missing inputs with exit 2 and
redacted error output. No new output on invalid input; existing report
bytes preserved on refusal. Twenty subprocesses and 28 existing PE unit
tests PASS; source audit PASS. Positive pinned-package CLI comparisons
were not exercised; no package pin was changed and no executable ran.
Shared read_local hardlink acceptance reproduced for subsequent hardening.
No hardware or release acceptance. Hosted qualification pending.

## Shared artifact reader identity checks (candidate)

The common read_local artifact reader uses read_bounded_file with its
existing 256 MiB budget. Translate validation errors to BundleError;
retain OS I/O error behavior. Reject hardlinks, symlinks where supported,
nonregular or missing files, oversized inputs and same-size replacement
at the final identity check. Reduced-budget fixture tests exact boundary
without allocating a 256 MiB test buffer; assert the production limit.
57 targeted tests and source audit PASS. No binary execution, hardware
or release acceptance. Hosted qualification pending.

## Direct artifact reader consolidation (candidate)

.NET bundle and component inventories use the shared 256 MiB bounded
reader. Job CPU and tray resource CSV readers and the SBOM schema input
reader use the existing 2 MiB evidence budget; SBOM documents must remain
nonempty. CSV command errors retain exit 1 but report exception type
instead of potentially sensitive input or local paths. Three new tests
exercise an inert valid bundle, hardlink refusal, exact SBOM size boundary
and malformed/missing CSV CLI refusal. 43 targeted tests and audit PASS.
No physical or release acceptance, no executable launch. Hosted CI pending.

## Audit, pin and staged notice reader hardening (candidate)

Code Audit reads stable source/baseline files within its existing 1 MiB
budget, and rejects ambiguous or excessively nested baseline JSON.
Inno component pins now use bounded 2 MiB evidence reads and strict
JSON parsing before compiler inspection. Windows notice staging verifies
written bytes under the expected size budget with shared file identity
checks; linked staged files cannot produce a completion manifest.
Four new regression tests cover these refusal paths; 48 targeted tests
and source audit PASS. No executable launch, hardware or release action.
Hosted qualification pending.

## Windows profile backup reader identity (candidate)

Profile backup uses shared bounded descriptor identity checks, with its
existing 8 MiB per-file and 64 MiB aggregate limits. Profile allowlist,
repeat reads, directory limits and isolated restore rehearsal are retained.
Backup manifest uses strict 2 MiB JSON evidence validation (well above
its bounded file inventory). Missing Windows cross-API creation timestamp
is a controlled validation failure. Two new regression methods cover
same-size path replacement, reduced per-file budget and ambiguous backup
manifest. Windows timestamp tests now exercise shared implementation.
52 targeted tests and audit PASS. No live profile, hardware or release
acceptance. Hosted qualification pending.

## Notice transport and streaming digest identity (candidate)

Notice tree and ZIP use shared bounded identity checks with the existing
1 MiB total budget, nonempty requirement and BundleError validation
contract. Installer/compiler file_digest preserves streaming SHA-256
in 1 MiB chunks, validates regular single-link identity before opening,
compares Windows-compatible cross-API metadata and checks descriptor
and path identity after hashing. Four new regression methods cover
hardlinks, ZIP extent and nonempty inputs, multi-chunk hash equality and
same-size pathname replacement. 60 targeted tests and audit PASS.
No binary execution, hardware or release acceptance. Hosted CI pending.

## Advisory snapshot and ISSig record readers (candidate)

NuGet snapshots use the 16 MiB identity-checked reader, UTF-8 with optional
BOM, raw byte SHA-256, bounded structural depth, duplicate member rejection
and refusal of NaN/Infinity. ISSig records use a single identity-checked
read under the original 4096-byte limit, checking any expected pin against
those same bytes before ASCII parsing. Existing OpenSSL ECDSA regression
runs on synthetic inputs; no vendor signing or trust changes. Three new
regression methods, 44 targeted tests and audit PASS. No snapshot freshness
or authenticity, hardware or release admission. Hosted CI pending.

## Advisory CLI process qualification (candidate)

Three new test methods exercise 12 real CLI subprocesses against local
synthetic NuGet base/update snapshots, scoped BOM binding fixtures and
OSV query/response fixtures. Check exit 0 without matching observations,
exit 2 with positive observations or invalid input, retained evidence,
no output for invalid evidence, existing report byte preservation and
redacted local paths. No network calls or authenticity, freshness or
release admission inference. 15 targeted test methods and audit PASS.
Hosted qualification pending.

## Streaming digest and byte-count pairing (candidate)

file_digest_size returns the digest and actual observed byte count after
existing bounded 1 MiB chunk streaming and descriptor/path identity
checks. file_digest retains its digest-only contract. ISSig and Inno
component comparison no longer separately stat the file for size after
hashing. Three regression methods cover multi-chunk bytes, size limit,
empty-file refusal and consumer checks without a following stat. The
ISSig metadata isolation test mocks crypto only; the existing native
OpenSSL verification test remains enabled. 50 targeted tests and audit
PASS. No publisher trust, hardware or release admission. Hosted CI pending.

## Strict release document parsing (candidate)

Scoped SBOM documents, product notice lifecycle, installer candidate and
uninstaller manifests share the existing strict evidence JSON decoder.
Optional UTF-8 BOM is explicit for these callers; default evidence JSON
policy remains unchanged. Raw SHA-256 identities and exact manifest
schema checks remain unchanged. SBOM direct parsing enforces 2 MiB;
lifecycle and installer/uninstaller manifest parsing enforce 64 KiB
including BOM. Three regression methods cover valid BOM, exact bounds,
duplicate decoded keys, nonstandard constants and excessive depth.
47 targeted tests and source audit PASS. Hosted qualification pending;
no publisher trust, hardware or release admission inferred.

## Strict dependency and native catalog parsing (candidate)

NuGet assets, embedded .NET deps, Inno compiler inventory and three native
catalog readers now share the strict bounded UTF-8 JSON decoder, with
optional BOM. Previously implicit UTF-16/32 decoding of bytes in five
readers is no longer accepted; reviewed formats are UTF-8. Preserve exact
byte hashes, existing 2 MiB evidence / 64 KiB compiler member limits and
native labels. Keep the legacy unique_pairs hook for advisory snapshots.
Four new regression methods cover valid BOM, bounds, ambiguous decoded
keys, nonstandard constants, depth, and both Apple editions. 64 targeted
tests and source audit PASS. Hosted qualification pending; no physical
acceptance or release admission inferred.

## Remaining strict JSON response and manifest parsing (candidate)

SDK manifest, pinned notice manifest, code-audit result within Offline QA,
and synthetic Apple worker response use the shared strict JSON decoder.
Existing manifest byte pins are unchanged; malformed hash-qualified input
fails before graph loading or notice acceptance. Duplicate PASS status
and nonstandard constants cannot clear the QA gate. Worker responses
remain the exact synthetic object, with empty stderr and a 4096-byte
post-capture ceiling. This does not limit live subprocess capture memory;
that remains a separate follow-up. Four regression methods, 48 targeted
tests and audit PASS. Hosted qualification pending. No native hardware,
physical acceptance or release admission inferred.

## Bounded direct Apple worker subprocess capture (candidate)

Concurrent unbuffered pipe readers retain at most 4097 stdout bytes and
one stderr byte. Accept at most 4096 stdout bytes and empty stderr, use
one deadline for reads and process wait, close stdin, kill/reap direct
child on refusal or timeout. Real inert Python children test exact cap,
overflow, stderr, nonzero exit, timeout and closed pipes. OpenSSL verifier
no longer buffers unused diagnostics; existing real ECDSA test remains.
Three new regression methods, 44 targeted tests and source audit PASS.
Reader setup is part of startup timing; compare measurements only with
matching collector revisions. This is not a general process-tree
supervisor. Hosted qualification pending; no physical acceptance or
release admission inferred.

## Shared bounded subprocess capture (candidate)

The shared direct-child capture retains at most the caller's output limit
plus one byte. Apple worker semantics are unchanged. Inno compiler merges
stdout/stderr under a 2 MiB ceiling, requires the single reviewed banner
and retains its 300-second deadline. Darwin getconf has a 4096-byte cap,
five-second deadline and single absolute path validation. Native self-test
and lease probe stdin are closed. Four new regression methods exercise
real inert children, merged output and working directory, mocked compiler
banner validation, mocked getconf path validation and native stdin.
55 targeted tests and source audit PASS. No actual Windows compilation,
lease acquisition or HID/device access; not a process-tree supervisor.
Hosted qualification pending; no release admission inferred.

## Bounded QA metadata and captured output (candidate)

Git stdout is capped at 2 MiB; C compiler metadata at 64 KiB, retaining
only its first 256 characters. Both preserve the existing ten-second
limit and discarded stderr. Retained step stdout uses the shared bounded
capture with the 2 MiB evidence ceiling; ordinary nonzero exits retain
bounded bytes and their actual exit code. Overflow or timeout leaves an
empty exclusively created output and ERROR or TIMEOUT, respectively.
Direct file output by the JUnit emitter remains a separate task.
Four new regression methods exercise inert processes and metadata mocks;
51 targeted tests and audit PASS. Hosted qualification pending, no
hardware or release admission inferred.

## Bounded QA evidence writers (candidate)

BoundedText counts UTF-8 bytes and the target newline policy before each
write. JUnit and QA source/summary JSON serialize under the existing
2 MiB ceiling before exclusive destination creation; preserve legacy
byte formatting. Other JSON reports retain their existing writer defaults.
Manifest serialization is bounded in its temporary file, preserving fsync,
atomic no-replace link and failure cleanup. Four regression methods cover
UTF-8/CRLF, exact byte limits, no-clobber, overflow refusal and manifest
cleanup. 42 targeted tests and audit PASS. Hosted qualification pending;
no hardware or release admission inferred.

## QA producer and verifier status parity (candidate)

Producer and verifier share strict process status/exit-code and audit
zero-debt checks. Producer rechecks clean checkout commit/tree at the
end of the run; changed identity, contradictory audit PASS or invalid
exit evidence cannot produce an overall PASS. Three regression methods
exercise common rules, source drift and persisted failed summaries.
45 targeted tests and source audit PASS. Hosted qualification pending;
no physical acceptance or release admission inferred. Generated bytecode
is disposable; keep qualified evidence and source history intact.

## Blank acceptance kit staging cleanup (candidate)

Validate all six known filenames and strict bounded JSON serialization
before creating output. Preserve UTF-8 and platform newline bytes.
Exclusive file creation remains required; on ordinary staging failure,
remove only files recorded as created by that attempt whose inode/device
and single-link identity still match, and remove the directory only if
empty. Unexpected files are preserved. This is not atomic multi-file
publication, crash recovery or protection against hostile concurrent
filesystem mutation. Three regression methods cover prevalidation,
partial failure cleanup and unexpected file preservation. 31 targeted
tests and source audit PASS. Actual pinned inputs reproduce all six
blank form files byte-for-byte and the prior normalized admission report
(57 hardware and six interactive NOT_RUN); temporary replay removed.
No live hardware, installation or release admission inferred.

## Local installer staging hardening (candidate)

Build output must be entirely empty, including unrelated entries; the
compiler entry rechecks it. The current Inno trust CI uses a separate
empty directory and moves its four known outputs without replacement
into the existing evidence layout. Historical pinned-source compilation
workflow unchanged. Payload staging uses exclusive creation and bounded
post-write SHA-256/size verification. Ordinary failures clean only
matching created file/directory identities, with no recursive deletion.
Three regressions exercise unrelated output, wrong digest and short
write with unexpected file preservation. 28 targeted tests and source
audit PASS. Real staging of the exact retained Windows artifact against
clean f939fea temporary checkout produced 149626979 bytes with SHA-256
91f8eea23bd06d926fc2d665d3b69bda64da385cf0051cfeae7a0844a7ff9a6c;
repeat refused without clobber. Temporary EXE and checkout removed.
No local compiler or application execution; no crash recovery, hostile
concurrency or release admission claim. Hosted qualification pending.

## Windows notice staging completion (candidate)

Precompute the original LF manifest and enforce the existing aggregate
1 MiB notice transport ceiling before creating output. Exclusive staging
flushes each file and checks the exact directory entries and all nine
notice bytes before publishing the completion marker through a same-folder
no-replace hardlink. Verify the final manifest after removing its staging
name. Ordinary failures clean matching owned entries only, with no
recursive deletion or clobber. The prior portable payload cleanup helper
is shared unchanged. Unsupported hardlink publication fails closed;
this is not a crash-atomic multi-file transaction or hostile-concurrency
protection. Three new regression methods cover write failure, publication
failure/conflict and extra-entry refusal. 30 targeted tests and source
audit PASS. Replay from the exact retained notice-bearing portable ZIP
uses verified retained package notice bytes in place of NuGet collection;
all nine files and manifest are byte-for-byte identical, including pinned
manifest b151b2a7ed4f40ef0859b2f846c87b4211290751b8092eba0aac69bdaac0649c.
Temporary replay removed. Fresh NuGet extraction and hosted qualification
are not yet claimed; no release admission inferred.

## Exact beta.61 finalization Setup workflow (candidate)

Separate qualification pins application source 6d2226dd and tree
5171ca0a, portable artifact 15461377195 and app 35daf2f4, without a
fresh application build. Reuse reviewed vendor authentication and notice
staging. Two reproducible builds in distinct empty directories must match
byte-for-byte, with all 15 solid payload files verified, then run scoped
silent lifecycle, upgrade/reinstall and signature observations. Upload
only 14 specified JSON documents; no executable retention, real hardware
acceptance, production migration or release operation. Historical workflow
and release hold unchanged. Three new source contract methods and six
historical workflow tests PASS; embedded Python syntax, YAML parse and
source audit PASS. Hosted Windows execution pending.

## Exact High Sierra build 6 candidate (candidate)

The current public legacy tag is v0.3.0-highsierra.5; the retained
6d2226dd dispatch app reports CFBundleVersion 1. Do not relabel it as
.6. A separate workflow checks out the exact same source/tree, sets
AJAZZ_HIGHSIERRA_BUILD_NUMBER=6 using the existing build entrypoint,
retains the original synthetic test and worker checks, checks the exact
bundle version, minimum macOS 10.13 and Intel architecture, performs
strict codesign integrity and verifies the package checksum. Uploads
CI build artifacts only; no tags, release commands or signing trust
claim. Two source contract tests, YAML and embedded Bash syntax and
source audit PASS. Hosted native execution pending. Previous archive
and qualification remain unchanged; fresh artifact identities and
acceptance forms required. No actual macOS 10.13 launch inferred.
