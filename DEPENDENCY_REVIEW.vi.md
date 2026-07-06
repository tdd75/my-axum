# Rà soát dependency Rust · 27/12/2026

53 dependency thường và 2 dependency test. Cả 55 bản được chọn trong Cargo.lock đều khớp bản stable mới nhất trên crates.io lúc tra cứu và chưa bị rút (yank). 42 repo GitHub được liên kết đều chưa archive.

## Nên làm theo thứ tự nào?

1. **Cập nhật các bản gián tiếp có cảnh báo** ở bảng cuối. Ưu tiên nhánh HTTP và TLS đang dùng. Kiểm tra lại cây sau khi cập nhật và chạy test. Cảnh báo theo phiên bản chưa chứng minh ứng dụng bị ảnh hưởng khi chạy.
2. **Bỏ driver thừa** nếu chỉ dùng PostgreSQL và SQLite. Thử trên bản sao với `toasty-cli = { version = "0.12.0", default-features = false, features = ["postgresql", "sqlite"] }` giảm từ 545 xuống 534 cặp tên và phiên bản kể cả package gốc trên Windows, gồm cả việc bỏ sqlx-mysql và webpki-roots. Đã kiểm tra bằng cargo tree, chưa biên dịch CLI hay thử migration.
3. **Dọn khai báo**. Đổi import ở `src/core/async/messaging/consumer/adapter/redis.rs:3` thành `use futures::StreamExt;`. Bỏ khai báo trực tiếp futures-util. Chuyển tower cùng feature util sang dev-dependencies vì chỉ test gọi ServiceExt. Cả hai vẫn là phụ thuộc gián tiếp.
4. **Lên kế hoạch thay chrono**. RustSec đánh dấu cả chrono và chrono-tz ngừng bảo trì. Có 28 file src dùng chrono:: và utoipa bật feature chrono. Xem xét jiff hoặc time, kiểm tra định dạng JSON, múi giờ, thời hạn token và OpenAPI. tokio-cron-scheduler kéo cả hai crate thời gian, nên cần xử lý lịch chạy ở src/core/async/cron.rs nếu muốn bỏ hẳn. Kiểm tra biểu thức lịch và thời điểm chạy tiếp theo.
5. **Tuỳ nhu cầu**. serde_urlencoded chỉ được gọi ở lang_layer.rs và cookie_service.rs. Nếu đổi sang form_urlencoded::parse, giữ cách xử lý tham số trùng (giá trị cuối), dấu cộng và percent encoding. Axum và reqwest vẫn kéo serde_urlencoded. Chỉ gỡ mimalloc sau khi đo tải và RAM. Nếu không xuất OTLP, cân nhắc đặt cả 5 crate OpenTelemetry sau một Cargo feature vì src/config/telemetry.rs dùng đủ cả 5.

## Cách đọc

Mỗi tên dẫn đến crates.io. Lượt tải tính cho mọi phiên bản, cột gần đây dùng recent_downloads của registry (khoảng 90 ngày), có cả CI và phụ thuộc gián tiếp. Ngày phát hành là ngày của bản đang khóa. Cột GitHub dẫn đến repo, ghi số sao và ngày push theo UTC cho cả repo, có thể bao gồm thay đổi ở crate khác.

Mức phổ biến do người rà soát quy ước theo lượt tải gần đây. Cao từ 10 triệu, vừa từ 1 triệu, nhỏ dưới 1 triệu. Xếp loại bảo trì dựa trên RustSec trước, sau đó xem repo có push và crate có release trong 12 tháng gần nhất hay không. Đây là tín hiệu hoạt động, chưa đánh giá khả năng phản hồi từng issue hay kiểm toán mã nguồn upstream.

## HTTP, WebSocket và OpenAPI

| Crate | Bản khóa | Tải gần đây | Tổng tải | Phổ biến | Phát hành | GitHub ★ · push | Bảo trì | Vai trò / đề xuất |
|---|---|---:|---:|---|---|---|---|---|
| [axum](https://crates.io/crates/axum) | 0.8.9 | 220,341,667 | 711,373,469 | Cao | 2026-04-14 | [28,351 · 2026-12-26](https://github.com/tokio-rs/axum) | Có hoạt động | Router và WebSocket |
| [tower](https://crates.io/crates/tower) | 0.5.3 | 323,079,093 | 1,014,916,105 | Cao | 2026-01-12 | [4,442 · 2026-06-22](https://github.com/tower-rs/tower) | Có hoạt động | Chuyển sang dev-dependencies |
| [tower-http](https://crates.io/crates/tower-http) | 0.7.1 | 299,081,678 | 781,781,008 | Cao | 2026-08-31 | [1,014 · 2026-12-27](https://github.com/tower-rs/tower-http) | Có hoạt động | CORS và trace |
| [http](https://crates.io/crates/http) | 1.6.0 | 437,432,741 | 1,492,600,640 | Cao | 2026-12-01 | [1,402 · 2026-12-17](https://github.com/hyperium/http) | Có hoạt động | Có thể dùng axum::http |
| [reqwest](https://crates.io/crates/reqwest) | 0.13.5 | 342,629,230 | 1,093,287,015 | Cao | 2026-09-08 | [12,050 · 2026-12-25](https://github.com/seanmonstar/reqwest) | Có hoạt động | HTTP client |
| [utoipa](https://crates.io/crates/utoipa) | 6.0.0 | 30,903,696 | 80,243,106 | Cao | 2026-09-22 | [4,191 · 2026-12-25](https://github.com/juhaku/utoipa) | Có hoạt động | Schema API |
| [utoipa-swagger-ui](https://crates.io/crates/utoipa-swagger-ui) | 10.0.2 | 7,862,959 | 31,037,741 | Vừa | 2026-10-20 | [4,191 · 2026-12-25](https://github.com/juhaku/utoipa) | Có hoạt động | Giữ nếu phục vụ Swagger UI |

## Async, worker và lịch chạy

| Crate | Bản khóa | Tải gần đây | Tổng tải | Phổ biến | Phát hành | GitHub ★ · push | Bảo trì | Vai trò / đề xuất |
|---|---|---:|---:|---|---|---|---|---|
| [tokio](https://crates.io/crates/tokio) | 1.55.0 | 406,951,458 | 1,414,422,497 | Cao | 2026-12-20 | [34,255 · 2026-12-27](https://github.com/tokio-rs/tokio) | Có hoạt động | Runtime |
| [tokio-util](https://crates.io/crates/tokio-util) | 0.7.20 | 319,208,418 | 1,126,785,209 | Cao | 2026-10-09 | [34,255 · 2026-12-27](https://github.com/tokio-rs/tokio) | Có hoạt động | CancellationToken |
| [tokio-cron-scheduler](https://crates.io/crates/tokio-cron-scheduler) | 0.15.1 | 1,946,290 | 8,324,840 | Vừa | 2025-10-28 | [748 · 2025-10-28](https://github.com/mvniekerk/tokio-cron-scheduler) | Ít hoạt động | Xem xét thay cùng chrono |
| [async-trait](https://crates.io/crates/async-trait) | 0.1.95 | 282,087,641 | 968,652,812 | Cao | 2026-12-26 | [2,219 · 2026-12-26](https://github.com/dtolnay/async-trait) | Có hoạt động | Trait async |
| [futures](https://crates.io/crates/futures) | 0.3.34 | 267,888,763 | 1,081,737,505 | Cao | 2026-08-11 | [5,955 · 2026-12-21](https://github.com/rust-lang/futures-rs) | Có hoạt động | Giữ làm đầu mối cho stream |
| [futures-util](https://crates.io/crates/futures-util) | 0.3.34 | 411,973,001 | 1,360,665,754 | Cao | 2026-08-11 | [5,955 · 2026-12-21](https://github.com/rust-lang/futures-rs) | Có hoạt động | Gộp import vào futures |

## Database, migration và broker

| Crate | Bản khóa | Tải gần đây | Tổng tải | Phổ biến | Phát hành | GitHub ★ · push | Bảo trì | Vai trò / đề xuất |
|---|---|---:|---:|---|---|---|---|---|
| [toasty](https://crates.io/crates/toasty) | 0.12.0 | 142,432 | 184,412 | Nhỏ | 2026-12-05 | [3,393 · 2026-12-24](https://github.com/tokio-rs/toasty) | Có hoạt động | Giữ ORM, hệ sinh thái nhỏ |
| [toasty-core](https://crates.io/crates/toasty-core) | 0.12.0 | 151,115 | 191,985 | Nhỏ | 2026-12-05 | [3,393 · 2026-12-24](https://github.com/tokio-rs/toasty) | Có hoạt động | Driver đo thời gian truy vấn |
| [toasty-cli](https://crates.io/crates/toasty-cli) | 0.12.0 | 60,987 | 71,187 | Nhỏ | 2026-12-05 | [3,393 · 2026-12-24](https://github.com/tokio-rs/toasty) | Có hoạt động | Tắt driver thừa |
| [redis](https://crates.io/crates/redis) | 1.8.6 | 45,191,278 | 152,898,498 | Cao | 2026-12-27 | [4,304 · 2026-12-27](https://github.com/redis-rs/redis-rs) | Có hoạt động | Cache và broker |

## Dữ liệu, thời gian và văn bản

| Crate | Bản khóa | Tải gần đây | Tổng tải | Phổ biến | Phát hành | GitHub ★ · push | Bảo trì | Vai trò / đề xuất |
|---|---|---:|---:|---|---|---|---|---|
| [serde](https://crates.io/crates/serde) | 1.0.230 | 575,946,834 | 2,027,878,970 | Cao | 2026-12-08 | [11,309 · 2026-12-24](https://github.com/serde-rs/serde) | Có hoạt động | Serialize và derive |
| [serde_json](https://crates.io/crates/serde_json) | 1.0.157 | 579,765,646 | 1,934,745,946 | Cao | 2026-12-07 | [5,769 · 2026-12-07](https://github.com/serde-rs/json) | Có hoạt động | JSON |
| [serde_urlencoded](https://crates.io/crates/serde_urlencoded) | 0.7.1 | 251,741,739 | 834,434,531 | Cao | 2022-01-17 | [266 · 2024-08-13](https://github.com/nox/serde_urlencoded) | Ít hoạt động | Có thể gộp vào form_urlencoded |
| [form_urlencoded](https://crates.io/crates/form_urlencoded) | 1.2.3 | 360,287,171 | 1,188,033,105 | Cao | 2026-11-20 | [1,601 · 2026-12-24](https://github.com/servo/rust-url) | Có hoạt động | OAuth, query, URL |
| [chrono](https://crates.io/crates/chrono) | 0.4.46 | 311,052,994 | 1,147,391,203 | Cao | 2026-12-10 | [4,038 · 2026-12-14](https://github.com/chronotope/chrono) | **Ngừng bảo trì** | Lên kế hoạch thay |
| [uuid](https://crates.io/crates/uuid) | 1.30.0 | 344,068,860 | 1,177,649,054 | Cao | 2026-12-22 | [1,354 · 2026-12-22](https://github.com/uuid-rs/uuid) | Có hoạt động | ID |
| [regex](https://crates.io/crates/regex) | 1.13.2 | 428,549,844 | 1,626,999,792 | Cao | 2026-11-18 | [4,088 · 2026-11-18](https://github.com/rust-lang/regex) | Có hoạt động | Biểu thức chính quy |
| [strum](https://crates.io/crates/strum) | 0.28.0 | 248,558,783 | 902,148,793 | Cao | 2026-02-22 | [2,496 · 2026-10-25](https://github.com/Peternator7/strum) | Có hoạt động | Enum derive |
| [unicode-normalization](https://crates.io/crates/unicode-normalization) | 0.1.26 | 212,465,346 | 800,415,330 | Cao | 2026-10-16 | [212 · 2026-10-29](https://github.com/unicode-rs/unicode-normalization) | Có hoạt động | Chuẩn hoá văn bản |
| [base64](https://crates.io/crates/base64) | 0.23.1 | 747,030,414 | 2,379,683,855 | Cao | 2026-08-04 | [748 · 2026-12-21](https://github.com/marshallpierce/rust-base64) | Có hoạt động | Mã hoá Base64 |

## Xác thực và bảo vệ dữ liệu

| Crate | Bản khóa | Tải gần đây | Tổng tải | Phổ biến | Phát hành | GitHub ★ · push | Bảo trì | Vai trò / đề xuất |
|---|---|---:|---:|---|---|---|---|---|
| [rand](https://crates.io/crates/rand) | 0.10.5 | 844,399,447 | 2,633,721,049 | Cao | 2026-12-09 | [2,201 · 2026-12-22](https://github.com/rust-random/rand) | Có hoạt động | Sinh số ngẫu nhiên |
| [jsonwebtoken](https://crates.io/crates/jsonwebtoken) | 12.0.0 | 94,729,816 | 293,283,977 | Cao | 2026-11-13 | [2,115 · 2026-12-05](https://github.com/Keats/jsonwebtoken) | Có hoạt động | JWT |
| [argon2](https://crates.io/crates/argon2) | 0.6.0 | 45,399,737 | 102,280,953 | Cao | 2026-08-27 | [932 · 2026-11-29](https://github.com/RustCrypto/password-hashes) | Có hoạt động | Hash mật khẩu |
| [webauthn-rs](https://crates.io/crates/webauthn-rs) | 0.6.3 | 5,098,181 | 12,309,484 | Vừa | 2026-12-10 | [735 · 2026-12-24](https://github.com/kanidm/webauthn-rs) | Có hoạt động | Passkey |
| [webauthn-rs-core](https://crates.io/crates/webauthn-rs-core) | 0.6.3 | 6,341,757 | 14,178,694 | Vừa | 2026-12-10 | [735 · 2026-12-24](https://github.com/kanidm/webauthn-rs) | Có hoạt động | ResidentKeyRequirement |
| [chacha20poly1305](https://crates.io/crates/chacha20poly1305) | 0.11.0 | 65,577,890 | 153,129,087 | Cao | 2026-06-28 | [986 · 2026-12-25](https://github.com/RustCrypto/AEADs) | Có hoạt động | Mã hoá có xác thực |
| [sha2](https://crates.io/crates/sha2) | 0.11.3 | 543,097,060 | 1,533,774,219 | Cao | 2026-11-30 | [2,397 · 2026-12-27](https://github.com/RustCrypto/hashes) | Có hoạt động | Hash SHA-256 |

## File, ảnh, email và bản dịch

| Crate | Bản khóa | Tải gần đây | Tổng tải | Phổ biến | Phát hành | GitHub ★ · push | Bảo trì | Vai trò / đề xuất |
|---|---|---:|---:|---|---|---|---|---|
| [opendal](https://crates.io/crates/opendal) | 0.60.0 | 7,739,033 | 23,993,337 | Vừa | 2026-12-08 | [5,589 · 2026-12-27](https://github.com/apache/opendal) | Có hoạt động | S3 và memory |
| [zip](https://crates.io/crates/zip) | 9.10.1 | 138,242,865 | 418,621,909 | Cao | 2026-12-22 | [398 · 2026-12-26](https://github.com/zip-rs/zip2) | Có hoạt động | Xuất file nén |
| [image](https://crates.io/crates/image) | 0.25.10 | 116,669,984 | 315,181,264 | Cao | 2026-03-10 | [5,952 · 2026-12-27](https://github.com/image-rs/image) | Có hoạt động | Xử lý ảnh |
| [lettre](https://crates.io/crates/lettre) | 0.11.27 | 12,450,932 | 31,350,775 | Cao | 2026-12-27 | [2,292 · 2026-12-27](https://github.com/lettre/lettre) | Có hoạt động | Giữ nếu hỗ trợ SMTP |
| [tera](https://crates.io/crates/tera) | 2.4.0 | 8,661,539 | 47,643,569 | Vừa | 2026-09-11 | [4,380 · 2026-12-24](https://github.com/Keats/tera) | Có hoạt động | Template |
| [rust-i18n](https://crates.io/crates/rust-i18n) | 4.2.4 | 3,619,563 | 7,229,202 | Vừa | 2026-09-29 | [704 · 2026-09-29](https://github.com/longbridge/rust-i18n) | Có hoạt động | Bản dịch |

## Log, trace và metrics

| Crate | Bản khóa | Tải gần đây | Tổng tải | Phổ biến | Phát hành | GitHub ★ · push | Bảo trì | Vai trò / đề xuất |
|---|---|---:|---:|---|---|---|---|---|
| [tracing](https://crates.io/crates/tracing) | 0.1.45 | 375,387,025 | 1,257,268,957 | Cao | 2026-12-14 | [7,108 · 2026-12-23](https://github.com/tokio-rs/tracing) | Có hoạt động | Ghi sự kiện |
| [tracing-subscriber](https://crates.io/crates/tracing-subscriber) | 0.3.24 | 254,333,960 | 884,768,757 | Cao | 2026-12-14 | [7,108 · 2026-12-23](https://github.com/tokio-rs/tracing) | Có hoạt động | Lọc và định dạng log |
| [tracing-appender](https://crates.io/crates/tracing-appender) | 0.2.6 | 61,735,570 | 181,373,420 | Cao | 2026-12-15 | [7,108 · 2026-12-23](https://github.com/tokio-rs/tracing) | Có hoạt động | Ghi log ra file |
| [opentelemetry](https://crates.io/crates/opentelemetry) | 0.33.1 | 111,385,497 | 386,693,637 | Cao | 2026-10-09 | [2,797 · 2026-12-25](https://github.com/open-telemetry/opentelemetry-rust) | Có hoạt động | API telemetry |
| [opentelemetry_sdk](https://crates.io/crates/opentelemetry_sdk) | 0.33.1 | 103,602,876 | 333,056,384 | Cao | 2026-10-09 | [2,797 · 2026-12-25](https://github.com/open-telemetry/opentelemetry-rust) | Có hoạt động | Provider |
| [opentelemetry-otlp](https://crates.io/crates/opentelemetry-otlp) | 0.33.1 | 69,348,868 | 230,442,441 | Cao | 2026-10-09 | [2,797 · 2026-12-25](https://github.com/open-telemetry/opentelemetry-rust) | Có hoạt động | Xuất OTLP |
| [opentelemetry-appender-tracing](https://crates.io/crates/opentelemetry-appender-tracing) | 0.33.1 | 15,019,431 | 34,857,306 | Cao | 2026-10-09 | [2,797 · 2026-12-25](https://github.com/open-telemetry/opentelemetry-rust) | Có hoạt động | Nối log với OTel |
| [tracing-opentelemetry](https://crates.io/crates/tracing-opentelemetry) | 0.34.0 | 78,187,522 | 289,545,853 | Cao | 2026-09-23 | [421 · 2026-12-03](https://github.com/tokio-rs/tracing-opentelemetry) | Có hoạt động | Nối trace với OTel |

## CLI, cấu hình, lỗi và bộ nhớ

| Crate | Bản khóa | Tải gần đây | Tổng tải | Phổ biến | Phát hành | GitHub ★ · push | Bảo trì | Vai trò / đề xuất |
|---|---|---:|---:|---|---|---|---|---|
| [clap](https://crates.io/crates/clap) | 4.6.10 | 351,402,896 | 1,524,775,694 | Cao | 2026-11-24 | [17,090 · 2026-12-01](https://github.com/clap-rs/clap) | Có hoạt động | CLI runbook |
| [dotenvy](https://crates.io/crates/dotenvy) | 0.15.7 | 88,660,858 | 262,315,737 | Cao | 2023-03-22 | [1,272 · 2026-08-18](https://github.com/allan2/dotenvy) | Bản stable cũ | Nạp .env cho app và CLI |
| [eyre](https://crates.io/crates/eyre) | 0.6.14 | 30,397,004 | 147,960,924 | Cao | 2026-08-11 | [1,792 · 2026-12-16](https://github.com/eyre-rs/eyre) | Có hoạt động | Lỗi nội bộ |
| [color-eyre](https://crates.io/crates/color-eyre) | 0.6.5 | 16,231,009 | 87,061,737 | Cao | 2025-05-30 | [1,792 · 2026-12-16](https://github.com/eyre-rs/eyre) | Bản stable cũ | Tuỳ chọn khi cần báo lỗi chi tiết |
| [mimalloc](https://crates.io/crates/mimalloc) | 3.7.3 | 42,920,900 | 100,441,587 | Cao | 2026-12-23 | [13,662 · 2026-12-24](https://github.com/microsoft/mimalloc) | Có hoạt động | Benchmark trước khi quyết định |

## Chỉ dùng khi test

| Crate | Bản khóa | Tải gần đây | Tổng tải | Phổ biến | Phát hành | GitHub ★ · push | Bảo trì | Vai trò / đề xuất |
|---|---|---:|---:|---|---|---|---|---|
| [tokio-tungstenite](https://crates.io/crates/tokio-tungstenite) | 0.30.0 | 153,650,475 | 440,858,805 | Cao | 2026-07-11 | [2,538 · 2026-10-24](https://github.com/snapview/tokio-tungstenite) | Có hoạt động | Test WebSocket |
| [webauthn-authenticator-rs](https://crates.io/crates/webauthn-authenticator-rs) | 0.6.3 | 2,826,662 | 5,490,568 | Vừa | 2026-12-10 | [735 · 2026-12-24](https://github.com/kanidm/webauthn-rs) | Có hoạt động | Test passkey |

## Cảnh báo theo Cargo.lock

Đối chiếu 751 mục dependency với [RustSec advisory-db](https://github.com/RustSec/advisory-db) ngày 26/12/2026 bằng script so khoảng phiên bản patched và unaffected, bỏ cảnh báo đã rút. Máy chưa cài cargo-audit. Cột Windows dùng `cargo tree --locked --offline -e normal,build` với feature mặc định. Dấu “Có” bao gồm cả công cụ build và CLI. “Không” vẫn có thể liên quan tới nền tảng hoặc feature khác. Các mức vá dưới đây lấy theo nhánh phiên bản hiện tại.

| Gói | Khóa | Windows | Loại | Bản vá từ | RustSec |
|---|---|---|---|---|---|
| chrono | 0.4.46 | Có | unmaintained | — | [2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) |
| chrono-tz | 0.10.4 | Có | unmaintained | — | [2026-0555](https://rustsec.org/advisories/RUSTSEC-2026-0555.html) |
| curve25519-dalek | 5.0.0 | Có | vulnerability | 5.1.0 | [2026-0620](https://rustsec.org/advisories/RUSTSEC-2026-0620.html) |
| event-listener | 5.4.1 | Có | unsound | 5.4.2 | [2026-0221](https://rustsec.org/advisories/RUSTSEC-2026-0221.html) |
| h2 | 0.4.15 | Có | vulnerability | 0.4.16 | [2026-0258](https://rustsec.org/advisories/RUSTSEC-2026-0258.html) |
| p521 | 0.14.0 | Có | vulnerability | 0.14.1 | [2026-0662](https://rustsec.org/advisories/RUSTSEC-2026-0662.html) |
| quinn-proto | 0.11.16 | Không | vulnerability | 0.11.19 | [2026-0338](https://rustsec.org/advisories/RUSTSEC-2026-0338.html), [2026-0339](https://rustsec.org/advisories/RUSTSEC-2026-0339.html), [2026-0340](https://rustsec.org/advisories/RUSTSEC-2026-0340.html), [2026-0341](https://rustsec.org/advisories/RUSTSEC-2026-0341.html), [2026-0342](https://rustsec.org/advisories/RUSTSEC-2026-0342.html), [2026-0523](https://rustsec.org/advisories/RUSTSEC-2026-0523.html), [2026-0524](https://rustsec.org/advisories/RUSTSEC-2026-0524.html) |
| quinn-udp | 0.5.15 | Không | vulnerability | 0.5.16 | [2026-0538](https://rustsec.org/advisories/RUSTSEC-2026-0538.html) |
| rustix | 1.1.4 | Không | unsound | 1.1.6 | [2026-0486](https://rustsec.org/advisories/RUSTSEC-2026-0486.html) |
| rustls | 0.23.41 | Có | vulnerability | 0.23.46 | [2026-0285](https://rustsec.org/advisories/RUSTSEC-2026-0285.html), [2026-0346](https://rustsec.org/advisories/RUSTSEC-2026-0346.html), [2026-0348](https://rustsec.org/advisories/RUSTSEC-2026-0348.html), [2026-0349](https://rustsec.org/advisories/RUSTSEC-2026-0349.html) |
| rustls-pemfile | 2.2.0 | Có | unmaintained | — | [2025-0134](https://rustsec.org/advisories/RUSTSEC-2025-0134.html) |
| rustls-webpki | 0.103.13 | Có | vulnerability | 0.103.16 | [2026-0382](https://rustsec.org/advisories/RUSTSEC-2026-0382.html) |
| url | 2.5.8 | Có | vulnerability | 2.5.9 | [2026-0592](https://rustsec.org/advisories/RUSTSEC-2026-0592.html) |
| webpki-root-certs | 1.0.8 | Không | vulnerability | 1.0.10 | [2026-0383](https://rustsec.org/advisories/RUSTSEC-2026-0383.html) |
| webpki-roots | 1.0.9 | Có | vulnerability | 1.0.10 | [2026-0381](https://rustsec.org/advisories/RUSTSEC-2026-0381.html) |

Các nhánh đáng chú ý theo cargo tree trên Windows

- hyper và reqwest dùng h2. reqwest và driver PostgreSQL của Toasty dùng rustls. Nhiều crate cùng dùng url.
- webauthn-rs-core dùng crypto-glue rồi tới p521. jsonwebtoken kéo ed25519-dalek và curve25519-dalek. JWT trong src/util/auth/jwt.rs dùng HS256 nên cần phân biệt dependency được biên dịch với thuật toán thực sự dùng.
- redis kéo async-lock và event-listener. toasty-driver-postgresql kéo rustls-pemfile. Theo dõi bản mới của driver cho phần này.
- unmaintained là thông báo bảo trì. unsound là cảnh báo về tính an toàn của mã Rust. vulnerability là thông báo lỗ hổng. Mở từng mã RustSec để xem điều kiện áp dụng.
