# Changelog

## v0.7.0 (2026-12-30)

### Features

- Play the effects of Hue lights ([#134](https://github.com/johanflint/hearth/pull/134))
- Control a device through the API ([#133](https://github.com/johanflint/hearth/pull/133))
- Send when a device was seen without a property change ([#129](https://github.com/johanflint/hearth/pull/129))
- Send the integrations with their gateways in the device snapshot ([#127](https://github.com/johanflint/hearth/pull/127))
- Expose the device claims through the API ([#126](https://github.com/johanflint/hearth/pull/126))
- Expose the gateways of each integration ([#125](https://github.com/johanflint/hearth/pull/125))
- Expose the software version and signal strength of devices ([#123](https://github.com/johanflint/hearth/pull/123))
- Type the event log values ([#121](https://github.com/johanflint/hearth/pull/121))
- Add the event log API ([#117](https://github.com/johanflint/hearth/pull/117))
- Add the event log ([#116](https://github.com/johanflint/hearth/pull/116))
- Sort devices, groups, and zones naturally by name ([#112](https://github.com/johanflint/hearth/pull/112))

### Bug Fixes

- Only claim a device when something controls it ([#132](https://github.com/johanflint/hearth/pull/132))
- Reconcile Hue devices, groups and zones after an SSE reconnect ([#118](https://github.com/johanflint/hearth/pull/118))

### Build System

- Upgrade server dependencies ([#124](https://github.com/johanflint/hearth/pull/124))
- Move the server into server/ and release it as a monorepo component ([#105](https://github.com/johanflint/hearth/pull/105))

## v0.6.0 (2026-11-24)

### Features

- Add tamper state to contact sensors ([#102](https://github.com/johanflint/hearth/pull/102))

### Build System

- Upgrade release-svp to 0.2.0 ([#100](https://github.com/johanflint/hearth/pull/100))

## v0.5.0 (2026-11-20)

### Features

- Add sleep modes to control overlapping sleeping runs ([#99](https://github.com/johanflint/hearth/pull/99))
- Secure API with tokens ([#98](https://github.com/johanflint/hearth/pull/98))
- Add attention tracking and API ([#96](https://github.com/johanflint/hearth/pull/96))

## v0.4.0 (2026-11-16)

### Features

- Add device event stream ([#95](https://github.com/johanflint/hearth/pull/95))
- Add API endpoints for listing and retrieving devices ([#94](https://github.com/johanflint/hearth/pull/94))
- Define comparison behavior for `None` values in expressions ([#93](https://github.com/johanflint/hearth/pull/93))
- Install Hearth as a systemd user service with `HEARTH_SERVICE=1` ([#92](https://github.com/johanflint/hearth/pull/92))
- Support Shelly presence sensor ([#88](https://github.com/johanflint/hearth/pull/88))
- Provision and control Shelly devices ([#87](https://github.com/johanflint/hearth/pull/87))
- Support Shelly devices ([#85](https://github.com/johanflint/hearth/pull/85))

### Bug Fixes

- Use the configured timezone in the flow engine ([#91](https://github.com/johanflint/hearth/pull/91))
- Fix scheduler freezing at the end of daylight saving time ([#89](https://github.com/johanflint/hearth/pull/89))

## v0.3.0 (2026-11-05)

### Features

- Add API endpoints to manage user-defined zones ([#83](https://github.com/johanflint/hearth/pull/83))
- Validate flows on create and update ([#82](https://github.com/johanflint/hearth/pull/82))
- Add API endpoints to manage user-defined groups ([#81](https://github.com/johanflint/hearth/pull/81))
- Add health status endpoint ([#80](https://github.com/johanflint/hearth/pull/80))
- Support zones ([#78](https://github.com/johanflint/hearth/pull/78))
- Optimise when sending group commands ([#77](https://github.com/johanflint/hearth/pull/77))
- Introduce control group action ([#76](https://github.com/johanflint/hearth/pull/76))
- Support groups ([#75](https://github.com/johanflint/hearth/pull/75))
- Add integrations ([#74](https://github.com/johanflint/hearth/pull/74))
- Manage presets ([#73](https://github.com/johanflint/hearth/pull/73))
- Add presets ([#72](https://github.com/johanflint/hearth/pull/72))
- Update light levels ([#69](https://github.com/johanflint/hearth/pull/69))
- Support contact sensors ([#68](https://github.com/johanflint/hearth/pull/68))
- Support temperature from motion sensors ([#67](https://github.com/johanflint/hearth/pull/67))
- Claim devices ([#66](https://github.com/johanflint/hearth/pull/66))
- Arithmetic expressions ([#65](https://github.com/johanflint/hearth/pull/65))
- Support expressions in property value ([#64](https://github.com/johanflint/hearth/pull/64))
- Support color literals ([#63](https://github.com/johanflint/hearth/pull/63))
- Validate flows ([#62](https://github.com/johanflint/hearth/pull/62))
- Support transitions ([#59](https://github.com/johanflint/hearth/pull/59))

### Miscellaneous Chores

- Format code with rustfmt ([#71](https://github.com/johanflint/hearth/pull/71))
- Fix warnings ([#61](https://github.com/johanflint/hearth/pull/61))

### Code Refactoring

- Rename persistence stores to repositories and group them in modules ([#84](https://github.com/johanflint/hearth/pull/84))
- Move `Value` to domain ([#70](https://github.com/johanflint/hearth/pull/70))

## v0.2.0 (2026-10-04)

### Features

- Add API endpoint to delete a flow ([#57](https://github.com/johanflint/hearth/pull/57))
- Create a flow ([#56](https://github.com/johanflint/hearth/pull/56))
- Retrieve flow by id ([#55](https://github.com/johanflint/hearth/pull/55))
- List the flows ([#54](https://github.com/johanflint/hearth/pull/54))
- Store flows in a database ([#53](https://github.com/johanflint/hearth/pull/53))
- Update a flow ([#52](https://github.com/johanflint/hearth/pull/52))
- Add battery level and state to devices ([#49](https://github.com/johanflint/hearth/pull/49))
- Connectivity ([#48](https://github.com/johanflint/hearth/pull/48))
- Support remotes ([#47](https://github.com/johanflint/hearth/pull/47))
- Support illuminance for motion sensors ([#46](https://github.com/johanflint/hearth/pull/46))
- Trigger reactive flows only when the relevant property actually changes ([#45](https://github.com/johanflint/hearth/pull/45))
- Support Hue motion sensors ([#43](https://github.com/johanflint/hearth/pull/43))
- Provide an installer script ([#40](https://github.com/johanflint/hearth/pull/40))

### Bug Fixes

- Fix `LogAction` not logging because of the log configuration ([#50](https://github.com/johanflint/hearth/pull/50))
- Allow setting readonly values from observers but not from flows ([#42](https://github.com/johanflint/hearth/pull/42))

### Code Refactoring

- Add flow service to separate flow operations from the HTTP API ([#58](https://github.com/johanflint/hearth/pull/58))
- Resume Sleep continuations with the exact `Arc<Flow>` that started them ([#51](https://github.com/johanflint/hearth/pull/51))

### Build System

- Pin Rust version ([#44](https://github.com/johanflint/hearth/pull/44))

## v0.1.0 (2026-09-17)

### Features

- Include default config ([#39](https://github.com/johanflint/hearth/pull/39))
- Implement metrics ([#21](https://github.com/johanflint/hearth/pull/21))
- Support polar days and nights ([#18](https://github.com/johanflint/hearth/pull/18))
- Deterministic conflict resolution ([#17](https://github.com/johanflint/hearth/pull/17))
- Support conditional nodes ([#16](https://github.com/johanflint/hearth/pull/16))
- Schedule sunrise/sunset events ([#15](https://github.com/johanflint/hearth/pull/15))
- Support temporal expressions ([#14](https://github.com/johanflint/hearth/pull/14))
- Support sleep node in flows ([#13](https://github.com/johanflint/hearth/pull/13))
- Scheduled events ([#12](https://github.com/johanflint/hearth/pull/12))
- Support and, or and not expressions ([#10](https://github.com/johanflint/hearth/pull/10))
- Set color property value ([#9](https://github.com/johanflint/hearth/pull/9))
- Introduce expressions ([#8](https://github.com/johanflint/hearth/pull/8))
- Set number property ([#7](https://github.com/johanflint/hearth/pull/7))
- Introduce commands ([#6](https://github.com/johanflint/hearth/pull/6))
- Update properties ([#5](https://github.com/johanflint/hearth/pull/5))
- Map Hue light properties ([#4](https://github.com/johanflint/hearth/pull/4))
- Flow engine ([#3](https://github.com/johanflint/hearth/pull/3))
- Hue observer ([#2](https://github.com/johanflint/hearth/pull/2))
- Listen to SSE stream ([#1](https://github.com/johanflint/hearth/pull/1))

### Bug Fixes

- Fix typo in Grafana SSE connection attempts metric ([#33](https://github.com/johanflint/hearth/pull/33))
- Fix panics by returning an error ([#32](https://github.com/johanflint/hearth/pull/32))
- Fix `Number` subtraction for mixed positive and negative integers ([#31](https://github.com/johanflint/hearth/pull/31))
- Prevent Hue light control panics ([#29](https://github.com/johanflint/hearth/pull/29))
- Fix client request timeout ([#28](https://github.com/johanflint/hearth/pull/28))
- Reject duplicate flow ids ([#27](https://github.com/johanflint/hearth/pull/27))
- Add a timeout to client requests ([#26](https://github.com/johanflint/hearth/pull/26))
- Fix `Number` addition for mixed positive and negative integers ([#25](https://github.com/johanflint/hearth/pull/25))
- Fix store not persisting property changes ([#22](https://github.com/johanflint/hearth/pull/22))
- Harden sse listener recovery ([#20](https://github.com/johanflint/hearth/pull/20))
- Prevent Hue color-temperature mapping panic ([#19](https://github.com/johanflint/hearth/pull/19))
- Fix SSE connection not always reconnecting ([#11](https://github.com/johanflint/hearth/pull/11))

### Miscellaneous Chores

- Observability through Prometheus and Grafana ([#24](https://github.com/johanflint/hearth/pull/24))

### Tests

- Introduce DeviceBuilder for streamlined test setup ([#23](https://github.com/johanflint/hearth/pull/23))

### Build System

- Create release workflows ([#37](https://github.com/johanflint/hearth/pull/37))

### Continuous Integration

- Improve ci pipeline ([#36](https://github.com/johanflint/hearth/pull/36))
- Fix CI workflow redundancy ([#34](https://github.com/johanflint/hearth/pull/34))
