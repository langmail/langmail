# Changelog

All notable changes to this project will be automatically documented in this file.
## [1.0.1] - 2026-12-21

### Bug Fixes

- Drop text at a font size or clipped height of 3px or less (#170)([2117f00](https://github.com/langmail/langmail/commit/2117f000aa329a8631628b05d57a6878869e2b3e))
## [1.0.0] - 2026-12-17

### Bug Fixes

- Keep style rules in SVG and MathML when deep nesting is dropped (#165) [**BREAKING**]([b8153ba](https://github.com/langmail/langmail/commit/b8153babf5e8b7b122cd80261aa22c39affcefbd))
## [0.16.3] - 2026-12-16

### Bug Fixes

- Follow the adoption agency for links and formatting elements around blocks (#161)([7640579](https://github.com/langmail/langmail/commit/7640579676ac6f6bd4aef70509d40ed73d945b58))
## [0.16.2] - 2026-12-15

### Bug Fixes

- **python**: Stop relying on pyo3's deprecated extension-module feature (#151)([7490e02](https://github.com/langmail/langmail/commit/7490e0234f5ab271efa8a9643eed5cd18f64df4d))
## [0.16.1] - 2026-12-15

### Bug Fixes

- Count HTML nesting at any depth before parsing (#154)([05740c4](https://github.com/langmail/langmail/commit/05740c4e5c22ea8df6cc297b54527e6aa82f318d))
- **python**: Upgrade pyo3 to 0.30 for RUSTSEC-2026-0176 and -0177 (#150)([e9a06da](https://github.com/langmail/langmail/commit/e9a06dabefc6ac6473e9715a268d34f32bef338a))
## [0.16.0] - 2026-12-14

### Features

- Keep forwarded emails in the body, inline and attached (#147)([85ea0bb](https://github.com/langmail/langmail/commit/85ea0bb2762bb05e64d34b74c8dc481a251ae442))
## [0.15.2] - 2026-12-14

### Bug Fixes

- Parse deep nesting of tags with attributes in linear time (#142)([7187e11](https://github.com/langmail/langmail/commit/7187e11f25da7ca5961a0a64eb78d7229a0a0274))
- **release**: Build the x86_64 Linux npm binary against an old glibc (#145)([0fce292](https://github.com/langmail/langmail/commit/0fce2925a45b41bacd3efc1cf4a5fb5cb1118a74))
## [0.15.1] - 2026-12-14

### Bug Fixes

- **thread**: Split an Outlook chain quoted inside a Gmail reply into its messages (#135)([579f344](https://github.com/langmail/langmail/commit/579f344f625f2217be9aa66ee044d0822692f07d))
- Cap HTML nesting depth so deep emails cannot overflow the stack (#127)([8f72d6b](https://github.com/langmail/langmail/commit/8f72d6bc49f7f59291d9c991e83d749faa63778b))
- **thread**: Read US-English Gmail attributions (#132)([0c6bfa5](https://github.com/langmail/langmail/commit/0c6bfa53cb39221aec76d9141ccff964cb224188))
## [0.15.0] - 2026-12-14

### Bug Fixes

- **thread**: Keep the messages an HTML Outlook reply quotes as thread history (#131)([e0983be](https://github.com/langmail/langmail/commit/e0983bec69dca05b12facbc24e0c455969ef7239))
- **links**: Restore inline link targets in linear time (#125)([7e83d98](https://github.com/langmail/langmail/commit/7e83d988e3e65850e86bbb7648ed2d782e14bf12))
- **ci**: Keep platform packages out of the lock file so npm ci works (#124)([9afb802](https://github.com/langmail/langmail/commit/9afb8026df897c31f2b2062e257b17d741a735b9))
- **node**: Show const enum members in the TypeScript doc examples (#122)([fcd1d8f](https://github.com/langmail/langmail/commit/fcd1d8f08772d936a2ef01c2e19b39c315da7029))
- Drop HTML text hidden by the email's own style rules (#121)([8d95918](https://github.com/langmail/langmail/commit/8d959183f2b420209d0d9dc47bb5c436ae355f15))

### Features

- **python**: Drop Python 3.10, which reached end of life (#123)([15db9c8](https://github.com/langmail/langmail/commit/15db9c892e28d0006ad14895e1ad3e47ac0f2b3e))
## [0.14.1] - 2026-12-10

### Bug Fixes

- **quotes**: Strip New Outlook and Outlook for Mac reply headers (#117)([b9042ce](https://github.com/langmail/langmail/commit/b9042cebef08f7d0a03079583965fcf57ad9a285))
## [0.14.0] - 2026-12-10

### Features

- Declare Rust 1.88 as the langmail crate's MSRV (#107)([57e32f2](https://github.com/langmail/langmail/commit/57e32f211550154612b098a193f0f181c373fac5))
## [0.13.0] - 2026-12-10

### Features

- Add a links option that keeps link targets inline (#109)([859c7d5](https://github.com/langmail/langmail/commit/859c7d56d2cb35f9ec623473f47194c101094462))
- Drop Node.js 18 and 20, which have reached end of life (#106)([9da95fc](https://github.com/langmail/langmail/commit/9da95fc0f0a5bfbbc60c6593d6da2e7f57c09b2e))
- **python**: Drop Python 3.9 and add PyPI classifiers (#105)([b0c3a46](https://github.com/langmail/langmail/commit/b0c3a465fdc78a7d4cfed792dc72973247130df1))
## [0.12.2] - 2026-12-10

### Bug Fixes

- **python**: Ship type stubs and a py.typed marker (#81)([1e5ecb1](https://github.com/langmail/langmail/commit/1e5ecb196d4eb18299375bf6c7e2934ede188b09))
## [0.12.1] - 2026-12-10

### Bug Fixes

- **ci**: Install release dependencies with npm install, not npm ci (#97)([f240a37](https://github.com/langmail/langmail/commit/f240a370defc8098f937484f4f408b7c8968d063))
## [0.12.0] - 2026-12-10

### Bug Fixes

- **python**: Build abi3 and musllinux wheels so pip install never needs Rust (#79)([e5c456c](https://github.com/langmail/langmail/commit/e5c456c012f7af35858c00c9d899becefdf9df5d))
- **quotes**: Strip German, French and Spanish Outlook reply headers (#84)([4169670](https://github.com/langmail/langmail/commit/416967065847c21f59456fe0e21d492ce42f1b9b))
- Drop HTML text the reader cannot see (#89)([36e85f3](https://github.com/langmail/langmail/commit/36e85f36b424254a4e9fa67f921e688583ee417f))
- **ci**: Release and check the generated binding loader (#91)([1437466](https://github.com/langmail/langmail/commit/143746632ae86b3ff699573f7c150cbe01dbf887))
- **node**: Ship the README in the npm package (#92)([fa96b32](https://github.com/langmail/langmail/commit/fa96b32c86d281b31b6e048acf6d71dccd1ea6bb))

### Features

- Ship usage docs and type stubs for AI coding agents (#87)([fc69303](https://github.com/langmail/langmail/commit/fc6930346c9cc4e0fb16647074d4c2b6de7bfc2d))
## [0.11.4] - 2026-12-10

### Bug Fixes

- Strip trailing footer boilerplate from the body (#88)([a4c40b5](https://github.com/langmail/langmail/commit/a4c40b5f0dbb25f1084f4ac5ab77828568292575))
## [0.11.3] - 2026-12-09

### Bug Fixes

- Point docs and package metadata to docs.langmail.me([2a04d3d](https://github.com/langmail/langmail/commit/2a04d3d9b8743bc77995ccce9860577fca4cf148))
- **newsletter**: Match Auto-Submitted and List-Unsubscribe-Post as named headers([49a620b](https://github.com/langmail/langmail/commit/49a620bf9c6f257c220bef5066b5bc1987a60125))

### Refactor

- **gmail**: Satisfy clippy question_mark lint([7309485](https://github.com/langmail/langmail/commit/730948531eaf75176216293742766ad3b4210ba2))
## [0.11.2] - 2026-04-29

### Bug Fixes

- **ci**: Resync npm lockfile during release prep([a6756eb](https://github.com/langmail/langmail/commit/a6756eb027fcd58c0bb4ce021df22d10ccb3905b))
- **date**: Fall back to Received header when Date is implausible([398d8cc](https://github.com/langmail/langmail/commit/398d8ccb409447d921165acd0d095ddd6db30197))
## [0.11.1] - 2026-04-21

### Bug Fixes

- **newsletter**: Use subdomain-aware domain matching([87ddc3c](https://github.com/langmail/langmail/commit/87ddc3c28082deba775bfeb7e1cb409fd1715053))
## [0.11.0] - 2026-04-21

### Features

- **preprocess**: Add is_newsletter detection to ProcessedEmail([82945ae](https://github.com/langmail/langmail/commit/82945ae4b27effa28a6ebeb88ab3f07294652384))
- **fixtures**: Add anonymized github-pr-comment and ghost-newsletter fixtures([5d9f8a4](https://github.com/langmail/langmail/commit/5d9f8a469558322172e19d196544746ad5927c67))

### Refactor

- **tests**: Move fixtures to top-level /fixtures directory([5bc904e](https://github.com/langmail/langmail/commit/5bc904e476fde3cd32486570cfe0d3443378fcc2))
## [0.10.1] - 2026-04-15

### Bug Fixes

- **gmail**: Address review feedback on Rust Gmail adapter([800d934](https://github.com/langmail/langmail/commit/800d9340d4b836f4b81f22d0a9d830d009ba10fa))

### Refactor

- **adapters**: Move Gmail preprocessing into Rust core([87b80f0](https://github.com/langmail/langmail/commit/87b80f0734f5ec46eb393b32c4236bacebcc2b98))
## [0.10.0] - 2026-04-14

### Features

- **node**: Export unprefixed aliases for Napi-prefixed types([927853f](https://github.com/langmail/langmail/commit/927853ff3cde154f13a3ff09a68ce060d16f9cfc))
## [0.9.0] - 2026-04-14

### Features

- **node**: Export unprefixed aliases for Napi-prefixed types([29a9a13](https://github.com/langmail/langmail/commit/29a9a13d7ef33b84b2fd4840c5690fd6989952f6))
## [0.8.0] - 2026-04-14

### Bug Fixes

- **gmail**: Round 2 of review feedback on preprocessGmail adapter([b48e742](https://github.com/langmail/langmail/commit/b48e7422c3746345bb77c790e29e1a563f6f32d2))

### Features

- Add preprocessGmail adapter for Gmail API responses([017a612](https://github.com/langmail/langmail/commit/017a612a623e776d6bdd81906c14e8ac466dd21a))

### Refactor

- **gmail**: Address code review feedback on preprocessGmail adapter([500a24c](https://github.com/langmail/langmail/commit/500a24c55bac1cc6625d68be13d20bb18095aa61))
## [0.7.0] - 2026-03-12

### Bug Fixes

- Address code review findings([8528f90](https://github.com/langmail/langmail/commit/8528f9076f26b43104b545b6ef5cff9bfa8e366c))
- **ci**: Fix release workflow and regenerate index.js for v0.7.0([888d333](https://github.com/langmail/langmail/commit/888d33343bf1328dd1a32f5facdfd002728f4d4b))
- **ci**: Regenerate Node.js bindings index in release workflow([36dc31e](https://github.com/langmail/langmail/commit/36dc31eadacfeeb9543aa2b14c180bac318e7329))
- **ci**: Regenerate Node.js bindings index in release workflow([0e7df60](https://github.com/langmail/langmail/commit/0e7df6031258a1b53bdda7935a5aa1fade838c7f))
- **ci**: Address code review findings in release workflow([50dbc4c](https://github.com/langmail/langmail/commit/50dbc4c0f2c0be51ae89fbda2638068466948308))

### Features

- **signature**: Improve corporate signature detection with markers([47576dc](https://github.com/langmail/langmail/commit/47576dc6ef6e3383cc3b3b83860e6fc505bd72e2))
## [0.6.0] - 2026-03-10

### Bug Fixes

- **types**: Add message separator in thread history rendering([a7f8edc](https://github.com/langmail/langmail/commit/a7f8edcce6e0c327f5ef6ffa392c4f943e1eb95d))

### Features

- Feat(thread): add spanish language support and improve timestamp
handling

- Add Spanish attribution pattern for email threading
- Add Spanish month names to month_to_number mapping
- Remove 'Z' suffix from ISO 8601 timestamps for consistency
- Optimize selector creation with lazy static initialization
- Replace Vec with HashSet for message deduplication
- Add documentation for to_llm_context_with_options method([acd54b7](https://github.com/langmail/langmail/commit/acd54b74b56298711408db45f92f44532b36a5fd))
- Add anonymize-fixture skill for LLM-based email anonymization([4c7387d](https://github.com/langmail/langmail/commit/4c7387d61b60f092ba61cfabea182d6099f451a3))
- Add thread history rendering with toLlmContextWithOptions([e9c8d7b](https://github.com/langmail/langmail/commit/e9c8d7b17feeec9eebfdcbbe7802c8c9f954cff5))
- Add thread message extraction and llm context rendering options([9d8def4](https://github.com/langmail/langmail/commit/9d8def4abf81c501da47610d056333e47b890a45))
- Feat: add thread message extraction and render modes for email
conversations

Add support for extracting and rendering email thread history from
quoted replies. Introduces:

- New `thread.rs` module for parsing blockquote attribution lines
  (German, English, French)
- `ThreadMessage` type with sender, timestamp, and body fields
- `RenderMode` enum and `LlmContextOptions` for controlling
  `to_llm_context` output
- `LatestOnly` mode (default) strips all quotes; `ThreadHistory` appends
  prior messages
- Attribution parsing extracts ISO 8601 timestamps and sender names from
  quote headers
- Direct HTML extraction from blockquotes excludes nested quotes and
  signatures
- Comprehensive tests with German Eventspace booking email fixtures([058b42a](https://github.com/langmail/langmail/commit/058b42aea6d779123d8bded647c3d9f930d0ef2a))
## [0.5.1] - 2026-03-06

### Refactor

- Rename langmail-core workspace dependency to langmail([a05b6ec](https://github.com/langmail/langmail/commit/a05b6ecc4675dbe945a190a1054ea0cd8471d429))
## [0.5.0] - 2026-03-06

### Features

- **langmail-python**: Add generate-import-lib feature to pyo3([b1f90fc](https://github.com/langmail/langmail/commit/b1f90fc407a7ba6f391ea478c87f2e288ef12122))
## [0.4.2] - 2026-03-06

### Bug Fixes

- Specify python versions for maturin build([090670a](https://github.com/langmail/langmail/commit/090670ac51ffd94f0d70423644591a9d88f0a4b3))
## [0.4.1] - 2026-03-06

### Bug Fixes

- Correct maturin cross-compilation for aarch64 wheels([b5d685b](https://github.com/langmail/langmail/commit/b5d685b4c7875ce57ed908af8d0ed88ebe3333bb))
## [0.4.0] - 2026-03-06

### Features

- Add python bindings via pyo3/maturin([24becc6](https://github.com/langmail/langmail/commit/24becc6342b81e2f605dbb0deda33fab5cd56fa5))
## [0.3.2] - 2026-03-06

### Bug Fixes

- **ci**: Align Cargo.toml version with package.json (0.3.2)([865a8b1](https://github.com/langmail/langmail/commit/865a8b13d810e690fab1d6f36de55c3d028d6e8e))
- **ci**: Switch code review to manual prompt approach([7482c72](https://github.com/langmail/langmail/commit/7482c72a975321c0b6ace33052e6c90033f63bd7))
- **ci**: Use --comment flag in code-review plugin prompt([1d8c6f3](https://github.com/langmail/langmail/commit/1d8c6f33fadcbf8bbee2d857d2100f122869cb18))
## [0.3.0] - 2026-02-23

### Bug Fixes

- Commit index.js to repo, remove CI artifact dance([76e4841](https://github.com/langmail/langmail/commit/76e484149f5bd6708a0e627125f723527a2afa68))

### Features

- Feat(core): add call-to-action extraction with json-ld and heuristic
scoring([3adc0f9](https://github.com/langmail/langmail/commit/3adc0f935909966bbd8d2e0f0bca7278d6503a12))

### Refactor

- Rename message_id to rfc_message_id for clarity([9c18ed8](https://github.com/langmail/langmail/commit/9c18ed8edcdd47897694528d37a8b1fad5434c21))
## [0.2.0] - 2026-02-23

### Bug Fixes

- Package name([05cb868](https://github.com/langmail/langmail/commit/05cb868a9044e17fd4e1dac93185c43311d38b12))
- Do not strip forwarded messages([3711bc1](https://github.com/langmail/langmail/commit/3711bc145218e8231ccb2871897bb195c2d2a7a1))
- Strip tables([07deed1](https://github.com/langmail/langmail/commit/07deed198e95a8850c02264a6461aa0db5211b6d))
- Remove leading space([a97a5f2](https://github.com/langmail/langmail/commit/a97a5f252b4fae885dc6033f4ff9c5209002a61f))
- Time formatting([a7757c0](https://github.com/langmail/langmail/commit/a7757c0b182591d2f6f5a4082533e135298ae0a3))
- Bullet points and numbered lists([206170d](https://github.com/langmail/langmail/commit/206170d65460ceb469b56a1444218b11f398ab5c))
- **npm**: Update test script to run node tests directly([41eb55c](https://github.com/langmail/langmail/commit/41eb55c6ff9d76e5594d0fb483e9c0eb1240c45a))
- **scripts**: Improve anonymizer regex robustness and QP handling([92fba4c](https://github.com/langmail/langmail/commit/92fba4cc0e3343f2d27531eaae7c65738a65442e))
- **scripts**: Handle MIME epilogue and avoid global regex footgun in anonymizer([c3512e2](https://github.com/langmail/langmail/commit/c3512e286bbf151c25c9ddec3500d868ccab9806))
- **scripts**: Improve robustness of email anonymization script([f131601](https://github.com/langmail/langmail/commit/f131601bfe8bd5e11972f3ac833a008a47bab3db))
- **types**: Add deprecated EmailOutput type alias for backwards compatibility([4510535](https://github.com/langmail/langmail/commit/4510535eb06a182412ebcc9660f00c1f3430ce99))

### Features

- Properly format hyperlinks as markdown([4fe9db9](https://github.com/langmail/langmail/commit/4fe9db9b289467cd375dff237f991a0afc9c95c6))
- **tests**: Add amie promo email fixture for testing([28fdf84](https://github.com/langmail/langmail/commit/28fdf840c37d1c68c6351fbfcc60a720ee86791a))
- **html,core**: Improve html entity decoding and body extraction([959adb5](https://github.com/langmail/langmail/commit/959adb520d4a1965a4e534e0112cb76a5c187a21))
- **core**: Improve text cleaning and whitespace handling([b565e98](https://github.com/langmail/langmail/commit/b565e98c636ba0de4d805956989758264d274211))
- **html**: Add html entity stripping for zero-width characters([9f56248](https://github.com/langmail/langmail/commit/9f56248a5b8a3a8d2d764cb235d9042cd812574a))
- **core**: Add zero-width character stripping([0aa332d](https://github.com/langmail/langmail/commit/0aa332db898161244455c3ad508401ab211ac69a))
- **types**: Add `toLlmContext` function to format email for llm prompts([db7f6ae](https://github.com/langmail/langmail/commit/db7f6ae8effc9786d226c99e3d3a156ca70b0534))
- **types**: Add `to_llm_context` method for email processing([2d94aa2](https://github.com/langmail/langmail/commit/2d94aa2de943e5f7bb2f0ddb4bf6f3a7935565ae))
- **scripts**: Enhance email anonymization for better PII handling([4506ed8](https://github.com/langmail/langmail/commit/4506ed84b7a7e37ca587084a90ff77bb11f201d1))
- **core**: Enhance qp text anonymization with preserving line breaks([a9059e9](https://github.com/langmail/langmail/commit/a9059e9fa7a654b43a4d58e1b84000a21b62dc60))
- **anonymize**: Enhance pii anonymization in email fixtures([a26f85d](https://github.com/langmail/langmail/commit/a26f85d15b728084042cba48dbc1c098acb729a4))
- **scripts**: Add email fixture anonymization script([b31e47c](https://github.com/langmail/langmail/commit/b31e47ce5bd06ba935aa1656808138f6f67a67eb))

### Refactor

- Formatting([fd33ed3](https://github.com/langmail/langmail/commit/fd33ed377f015c7c467230cac758025e8f41a865))
- Remove unnecessary blank line at end of `lib.rs`([79356be](https://github.com/langmail/langmail/commit/79356be9eb6ea8e550cf13044563070b2c2894f7))
- Refactor: improve whitespace and invisible character handling in email
preprocessing([8a6f1fa](https://github.com/langmail/langmail/commit/8a6f1fa83b62ca6d271bfcd9c49a22816f06f52c))
- Rename `EmailOutput` to `ProcessedEmail`([7ca0dd3](https://github.com/langmail/langmail/commit/7ca0dd346da11fc1c7a1f424217df5b39efcf3d4))

