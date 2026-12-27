---
name: rust-goc
description: Quy tắc làm mọi app Windows, macOS, Linux hoàn toàn bằng Rust theo nguyên lý gốc - không thư viện ngoài, tự vẽ toàn bộ giao diện bằng Rust trên CPU như cách Figma làm, giao diện kiểu iPhone sáng/tối, 4 ngôn ngữ Anh Trung Nga Việt, có cài đặt và nút gỡ, mỗi hệ đóng gói một file mở là cài. Dùng khi tạo app mới, viết lại app Electron/Python/web/C++ sang Rust, bỏ thư viện khỏi dự án Rust, hoặc thêm tính năng vào app làm theo kiểu này. Từ khoá - "app rust", "rust thuần", "không thư viện ngoài", "nguyên lý gốc", "một file exe".
---

# Làm app bằng Rust theo nguyên lý gốc

Áp dụng cho mọi app trên Windows, macOS và Linux, dùng chung một bộ mã. Tính năng thay đổi theo app, các quy tắc dưới đây thì không. Người dùng nói khác ở chỗ nào thì theo người dùng ở chỗ đó.

## Một app chuẩn cho cả ba hệ

`manh/` là app chuẩn, chạy được ngay trên Windows, macOS và Linux. Đây là thiết kế duy nhất: app mới hay app viết lại đều bắt đầu từ nó, giữ cấu trúc của nó, chỉ thay màn hình và phần xử lý.

- Không làm app riêng cho một hệ. Người dùng chỉ cần Windows thì vẫn dùng khung này, để sau khỏi làm lại.
- Gặp cách làm khác trong app cũ hay dự án khác thì theo `manh/`.
- Tìm ra cách tốt hơn, dùng được cho mọi app, thì đề nghị người dùng sửa vào `manh/`, không để mỗi app một kiểu.

## Triết lý: tối giản theo nguyên lý gốc

Bắt đầu từ việc người dùng cần làm, không bắt đầu từ app khác đang có gì.
1. Việc cốt lõi là gì? Viết trong một câu.
2. Cần ít nhất những gì để làm được việc đó? Chỉ làm chừng ấy.
3. Từng màn hình, nút, chữ, dòng mã, tệp: bỏ đi mà app vẫn làm tốt việc thì bỏ.

Mỗi màn hình có một việc chính. Tự chọn mặc định tốt thay vì thêm mục cài đặt. Tối giản là ít thứ hơn, không phải làm dở: không bỏ an toàn, kiểm tra lỗi hay dữ liệu của người dùng để cho gọn.

## 1. Chỉ Rust

- `[dependencies]` rỗng, hoặc chỉ có thư mục con của chính dự án. Không WebView, không Electron, không DLL kèm theo.
- Gọi thẳng hàm có sẵn của hệ điều hành (tự khai báo `extern`) cho việc chỉ hệ điều hành làm được: cửa sổ, chuột phím, tệp, TLS, mã hoá, micro, loa. Không dùng bộ vẽ hay nút có sẵn của hệ điều hành (Direct2D, GDI+, AppKit, GTK) cho giao diện.

**Khi tính năng cần thư viện ngoài:**
1. Tìm thư viện tốt nhất, đọc mã nguồn và giấy phép. Tải vào thư mục tạm, ngoài dự án.
2. Ghi ra đúng phần app cần. Bỏ phần còn lại.
3. Chạy bản gốc, lưu đầu vào và kết quả từng bước làm mẫu.
4. Viết lại phần đó bằng Rust, so từng bước với mẫu cho tới khi khớp.
5. Xoá thư viện và mã tải về. Dự án chỉ còn bản Rust, vài mẫu nhỏ để test, và ghi công nếu giấy phép yêu cầu.

Chép nguyên mã thư viện vào dự án vẫn là dùng thư viện. Giấy phép buộc mở mã nguồn (GPL, AGPL) thì báo người dùng trước khi viết theo. Không tự chế thuật toán mật mã, dùng của hệ điều hành. Phần nào quá lớn để viết lại thì nói rõ và để người dùng chọn.

## 2. Tự vẽ giao diện

Vẽ như Figma: Rust tự tính màu từng điểm ảnh, không ghép từ nút có sẵn của hệ thống. Nắm cách vẽ này thì vẽ được mọi thứ, từ một nút bấm tới nhân vật cử động, biểu đồ, bản đồ hay trình soạn thảo hình.

- **Tùy theo app.** Mã trong `manh/src/ui/` là điểm khởi đầu và ví dụ, không phải khuôn bắt buộc. App cần gì thì dùng nấy, sửa hoặc viết mới thoải mái. Bóng, chuyển màu, viền hay hiệu ứng chỉ thêm khi thiết kế của app cần, không dùng thì xoá mã đó.
- **Hình phức tạp** thì tách thành hình đơn giản, chọn kỹ thuật cho từng phần rồi ghép lại. Cách làm: `tham-khao/ve.md`, đọc trước khi vẽ.
- Thiếu kỹ thuật thì đọc cách thư viện khác làm rồi viết lại bằng Rust theo mục 1, không hạ thiết kế cho vừa mã có sẵn.
- Chạy trên CPU trước. Chỉ thêm card đồ họa khi đã đo thấy CPU không đủ.
- Chỉ vẽ khi có thay đổi, đứng yên thì CPU về 0.
- Ngoại lệ duy nhất là ô nhập chữ trên Windows: dùng ô EDIT có sẵn đặt khớp lên hình, để bộ gõ tiếng Việt và tiếng Trung chạy đúng. macOS và Linux thì ô nhập tự vẽ. Khung, nền, nút quanh nó vẫn tự vẽ.

## 3. Thiết kế

Đây là mặc định. App có phong cách riêng hoặc có mẫu thì theo mẫu.

- Kiểu iPhone: thẻ bo góc gom theo nhóm, khoảng cách rộng, nút trượt bật/tắt, danh sách nổi, bảng xác nhận trượt lên từ dưới. Chuyển động ngắn khoảng 0,2 giây, mượt.
- Hai giao diện **Dark** và **Light**, đổi ngay không cần mở lại. Lần đầu theo máy. Màu gom vào một bảng, mã vẽ không ghi màu trực tiếp.
- Tinh gọn: chỉ nhãn ngắn. Không câu giải thích, không chữ phụ, không phần tử thừa, không viền lộ, không chồng lấn.
- Mỗi loại (nút, công tắc, hàng, danh sách, thẻ) có một hàm vẽ dùng chung.
- Nét ở mọi tỉ lệ màn hình. Cửa sổ không vượt mép trên. Nội dung dài thì cuộn được.
- Có bản gốc hoặc ảnh mẫu thì làm giống nó, bằng cách vẽ của `manh/`.

## 4. Cài đặt: app nào cũng có

**Mỗi mục đúng một dòng**: tên bên trái, điều khiển bên phải. Không xếp hai mục chung một dòng, không chữ giải thích.
- Bật/tắt: nút trượt.
- Nhiều lựa chọn: chỉ hiện lựa chọn đang dùng, bấm vào mới mở danh sách để chọn, chọn xong tự đóng. Không bày hết ra màn hình.
- Hành động: chữ, bấm là chạy.

Theo thứ tự:
1. Phần riêng của app, chỉ những gì người dùng thật sự cần đổi.
2. **Giao diện**: Dark / Light.
3. **Language**: English, 中文, Русский, Tiếng Việt. Lần đầu theo ngôn ngữ máy, không thuộc bốn thứ tiếng thì English. Đổi là áp dụng ngay.
4. **Gỡ cài đặt**: luôn ở cuối cùng, chữ đỏ, bấm thì hỏi lại một lần bằng bảng của app.

**Dùng gì tải nấy.** Mô hình nặng hay phần phải tải thêm thì không kèm trong bộ cài. Mỗi thứ là một nút bật tắt, mặc định tắt, có ghi dung lượng. Bật thì tự tải và hiện phần trăm ngay trên dòng đó, xong là dùng được; mất mạng thì tải tiếp, đúng mã SHA-256 mới dùng. Tắt thì dừng và nhả RAM, tệp giữ lại để lần sau khỏi tải; gỡ app thì xoá hết.

Mọi chữ trong app, kể cả báo lỗi và bộ cài, nằm trong một bảng `[&str; 4]` nên thiếu bản dịch là không build được. Kiểm chữ Nga (thường dài nhất) không tràn, chữ Trung không ra ô vuông.

## 5. Cấu trúc chuẩn

App nào cũng đúng một khung này, để ai mở ra cũng biết tìm ở đâu:

```
src/main.rs      chỉ ghép ba lớp rồi gọi chạy
src/ui/          giao diện
src/engine/      xử lý
src/os/mod.rs    danh sách những gì mỗi hệ phải có
src/os/windows/  macos/  linux/  unix/
```

| Mã làm gì | Đặt ở |
|---|---|
| Vẽ, bố cục, màu, ngôn ngữ, chuột, phím, chuyển động | `ui` |
| Dữ liệu, luật của app, mô hình, giao thức mạng, cấu hình, lịch sử | `engine` |
| Cửa sổ, micro, loa, bộ nhớ tạm, cài và gỡ, cất khoá, HTTPS, chạy lệnh, nơi cất tệp | `os` |
| Một việc vừa có luật vừa gọi hệ điều hành | tách đôi: luật ở `engine`, lời gọi ở `os` |

- `ui` gọi `engine`, cả hai gọi `os`. `engine` không nhắc tới `ui`, nên test được mà không mở cửa sổ. `ui` không đọc tệp, không gọi mạng.
- Việc lâu chạy ở luồng của `engine`: `ui` gửi `Cmd`, `engine` trả `Event`.
- `os` nhận và trả kiểu của app, không để `HWND`, `NSWindow` hay chuỗi như `powershell` lọt ra ngoài. Mỗi hàm một việc, cùng tên ở cả ba hệ.
- Chữ đã dàn dòng, ảnh đã nạp để vẽ là của `ui`; `engine` chỉ giữ dữ liệu gốc.
- Tệp nào làm hai việc thì tách đôi.
- Phần dùng lại được thành thư mục con có `Cargo.toml` riêng, bên trong vẫn theo khung này.
- `build.rs` tự kiểm: mã riêng của một hệ nằm ngoài `os/` thì không build được. Không tắt phần kiểm này; thư mục con nào có mã thì thêm vào danh sách của nó.
- Chỉ làm máy chủ riêng khi nhiều máy dùng chung dữ liệu hoặc phải giữ khoá bí mật của chủ app. Khi đó tách `app/`, `server/`, `shared/`.

**Viết một lần, chạy ba hệ.** Viết và thử trên Windows; macOS và Linux dùng lại nguyên `ui` và `engine`. Cần thêm gì ở hệ điều hành thì thêm một hàm cùng tên vào cả ba thư mục; hệ nào chưa làm thì trả lỗi rõ ràng, không giả vờ chạy. Build được chưa phải là chạy đúng: mỗi hệ vẫn phải mở lên xem một lần trên máy thật.

## 6. Nhanh, nhẹ, gọn

- Chỉ vẽ lại phần thay đổi khi app lớn, cách làm ở `tham-khao/ve.md`.
- Luồng giao diện không bao giờ chờ. Mạng, tệp lớn, tính nặng chạy ở luồng khác rồi báo về.
- Đo trước khi tối ưu: thời gian mở, một lần vẽ, RAM, cỡ exe. Ghi số trước và sau.
- Tải lười: phông phụ, mô hình, ảnh chỉ nạp khi cần, dùng xong thì nhả. Tệp lớn thì ánh xạ vào bộ nhớ, không đọc hết.
- Bộ nhớ đệm nào cũng có giới hạn.
- Tính nặng: chia theo nhân CPU, dùng AVX2 khi máy có, luôn có đường dự phòng.
- Không mã thừa, không hàm trùng, không cảnh báo khi build.

**Ba cách build**, chi tiết ở `tham-khao/build.md`:
1. **GitHub tự build**: không cần cài gì, đẩy mã lên là có file cài. Mặc định khi máy chưa có công cụ.
2. **Microsoft (MSVC)**: nhanh nhất trên máy đã có Rust và Visual Studio Build Tools.
3. **Rust GNU**: nhẹ, không cần Visual Studio, chỉ để viết và thử.

**Dọn sau mỗi lần build**, không để dồn tới cuối:
1. Xem xong ảnh test, chép file cài ra ngoài `target/`, đè lên file cũ.
2. Xoá `target/`, ảnh chụp, bản thử, tệp tạm, mã tải về để tham khảo.
3. Trong dự án chỉ còn mã nguồn, `assets/`, README và file cài.

Chỉ xoá thứ do mình tạo trong dự án đang làm. Tệp của người dùng hoặc không rõ của ai thì hỏi. Đang sửa và build liên tục thì dọn một lần khi hết lượt đó.

## 7. Một file tự cài

App cũng chính là bộ cài. Mỗi hệ gửi đúng một file; người nhận mở lên là:
1. Tự đóng bản cũ đang chạy và cài đè, giữ nguyên dữ liệu và cài đặt.
2. Tạo lối tắt, nên tìm được bằng ô tìm kiếm của máy.
3. Gỡ được từ trong app.
4. Tự mở giao diện, cửa sổ hiện lên trước.

| | File gửi đi | Chỗ cài | Lối tắt |
|---|---|---|---|
| Windows | `<tên>-Setup.exe` | `%LOCALAPPDATA%\Programs` | Desktop, Start Menu, danh sách ứng dụng |
| macOS | `<tên>-macos.zip` chứa `.app` | `~/Applications` | Spotlight, Launchpad |
| Linux | `<tên>-linux.tar.gz` | `~/.local/share/<tên>` | Danh sách ứng dụng |

**Không bao giờ có hai bản cùng chạy.** Bản mới bảo bản cũ đóng, chờ nó lưu xong, quá hạn thì tắt hẳn, thay file rồi mới mở. Không tắt được thì dừng cài và báo, không chạy chồng. Chỉ có một chỗ cài, một lối tắt mỗi nơi. Áp dụng cả lúc phát triển: build xong thì chạy chính file đó để nó cài đè lên app trên máy, không mở thêm bản thứ hai từ `target/`.

Không hỏi quyền quản trị, không cần mạng để cài, không cần cài thêm gì (riêng Linux cần `curl` để vào mạng). Mở app lần nữa khi đang chạy thì đưa cửa sổ cũ lên. Gỡ thì xoá sạch app, lối tắt, đăng ký, khoá đã cất và dữ liệu.

## 8. Tự cập nhật qua GitHub

Dùng `manh/src/engine/update.rs`, kho ghi ở dòng `repository` trong `Cargo.toml`.
- Mở app thì tìm bản mới ở luồng phụ, có thì tải sẵn, không làm phiền. Lần mở sau tự cài đè. Muốn ngay thì bấm hàng **Cập nhật** trong cài đặt; hàng này chỉ hiện khi đã tải xong, nằm trên nút gỡ.
- Chỉ tải từ GitHub qua https, đúng mã SHA-256 mới chạy. Chỉ lên bản cao hơn. Mất mạng hay lỗi thì im lặng, app vẫn chạy.
- Kho phải công khai. Không muốn lộ mã nguồn thì lập kho riêng chỉ chứa file cài. Không bao giờ nhúng khoá GitHub vào app.
- Phát hành: tăng `version`, đẩy tag `v<version>`. GitHub build, thử cả ba hệ, đều đạt mới tạo Release với đủ ba file ở mục 7; app tự lấy đúng file của máy nó. Đăng lên là công khai nên chỉ làm khi người dùng bảo.

## 9. An toàn

**Dữ liệu ra Internet luôn mã hoá, khoá không bao giờ lộ, cập nhật chỉ nhận bản thật; tất cả do code trong `manh/` tự chặn ngầm, không làm phiền người dùng.**

## 10. Luôn có, không cần hỏi

- Nhớ vị trí cửa sổ và các lựa chọn. Bản mới đọc được dữ liệu của bản cũ.
- Lỗi thì báo ngắn, dễ hiểu, app không tắt ngang. Lỗi nặng ghi vào một tệp trong thư mục dữ liệu.
- Mất mạng thì phần không cần mạng vẫn chạy.
- Dùng được bằng bàn phím: Tab, Enter, Esc.

Hỏi người dùng khi app có thể cần: tên kho GitHub, chạy cùng máy lúc khởi động, ký số.

## README

Dưới 40 dòng, đủ năm phần: app làm gì (một câu, một ảnh), cách cài, cách dùng, cách build, cấu trúc thư mục. Lệnh trong README phải chạy thử được. Tính năng đổi thì sửa README cùng lúc. Không quảng cáo, không lặp lại mã.

## Các bước làm

**App mới**
1. Viết việc cốt lõi trong một câu. Hỏi tối đa vài câu thật cần, rồi liệt kê tính năng ít nhất và phần nào phải viết lại từ thư viện.
2. Chép `manh/` sang thư mục dự án, đổi `name`, `description` trong `Cargo.toml` và `assets/icon.ico`. Đã có sẵn cửa sổ, Dark/Light, 4 ngôn ngữ, cài đặt, gỡ, cập nhật.
3. Thiết kế màn hình theo việc của app rồi thay màn hình ví dụ `home`, viết phần xử lý trong `engine`. Xong tính năng nào thử tính năng đó.
4. Đóng gói, kiểm tra, giao file cài.

**Viết lại app đã có**: đọc `tham-khao/viet-lai.md` trước, làm đúng thứ tự trong đó. Tóm tắt: ghi lại bản gốc → chép `manh/` → bổ sung `os` cho cả ba hệ → `engine` → `ui` → so với bản gốc → mới thay bản cũ.

| `manh/` | Việc |
|---|---|
| `Cargo.toml`, `.cargo/`, `build.rs`, `assets/` | Cấu hình build, biểu tượng và phiên bản. Tên app chỉ sửa ở `Cargo.toml` |
| `.github/workflows/build.yml` | GitHub tự build, test, cài thử, phát hành |
| `src/os/` | Cửa sổ, chuột phím, ô nhập, mạng, cài và gỡ của Windows, macOS, Linux |
| `src/main.rs` | Ghép ba lớp rồi gọi chạy |
| `src/ui/` | Toàn bộ giao diện, từng tệp giải thích trong `ve.md` |
| `tests/app.rs` | Bộ test chung chạy trên file exe thật (Windows) |
| `src/engine/mod.rs` | Kênh `Cmd` và `Event` giữa giao diện và xử lý |
| `src/engine/update.rs` | Tìm, tải, kiểm tra và chạy bản mới từ GitHub |
| `src/engine/net.rs`, `json.rs`, `proc.rs`, `store.rs` | HTTPS, JSON, chạy lệnh ngoài, lưu tệp và khoá bí mật |

Tính năng nào app không cần thì xoá cả mã của nó. Gần xong thì xoá `#![allow(dead_code)]` và mọi thứ trình biên dịch báo thừa. App dòng lệnh thì bỏ `ui/`. Lỗi hay gặp với Windows, macOS, Linux, bộ cài, mô hình, AI, giọng nói: `tham-khao/kinh-nghiem.md`.

## Mã xử lý có sẵn để tham khảo

Galoa Bubble có vài phần xử lý khó đã viết xong bằng Rust. Cần đúng việc đó thì đọc tệp trong https://github.com/theblacknull/app-skill/tree/main/app-mau/galoa-bubble, không tải cả kho:

| Việc | Tệp |
|---|---|
| Gọi AI qua CLI có sẵn trên máy | `src/engine/api.rs` |
| Nhận giọng nói tiếng Việt | `src/engine/ear.rs`, `voice.rs` |
| Đọc tiếng Việt thành tiếng | `src/engine/say.rs`, `phone.rs`, `tts.rs` |
| AI dùng công cụ | `hermes/src/` |

Chỉ lấy phần xử lý. Giao diện, cửa sổ, cài đặt, đóng gói thì theo `manh/`: app đó chưa chuyển sang khung ba hệ.

## Kiểm tra trước khi giao

App nào cũng chạy đủ bộ test chung: tốc độ mở, tốc độ vẽ, RAM, rò bộ nhớ, CPU, không đơ, một bản, bấm loạn, dữ liệu hỏng, mất mạng, chữ lạ, màu, cỡ exe. Mã có sẵn trong `manh/`; mức tối đa, bài riêng theo loại app và lệnh chạy ở `tham-khao/kiem-tra.md`.

- [ ] `[dependencies]` không có gì ngoài dự án, mã thư viện tham khảo đã xoá
- [ ] Mã đúng chỗ theo bảng ở mục 5, phần kiểm trong `build.rs` còn bật
- [ ] Viết lại app cũ: danh sách tính năng đã đủ, ảnh khớp bản gốc, dữ liệu cũ mở được
- [ ] Phần an toàn trong `manh/` còn nguyên; app đọc tệp lạ, chạy lệnh, mở cổng hay cho AI dùng công cụ thì xem `tham-khao/an-toan.md`
- [ ] Đã thử bỏ từng nút, chữ, tệp thừa; README đúng với app
- [ ] Cả ba lệnh trong `kiem-tra.md` đạt, tính năng riêng có test, build release không cảnh báo
- [ ] Đã xem ảnh từng màn hình: Dark và Light, đủ 4 ngôn ngữ, tỉ lệ 100% và 150%
- [ ] Gõ tiếng Việt trong ô nhập, cuộn, kéo cửa sổ, mọi nút đều chạy
- [ ] Có bảng số đo: thời gian mở, vẽ, RAM, CPU, cỡ exe
- [ ] Cài mới, cài đè khi đang chạy, tìm trong ô tìm kiếm, tự mở sau khi cài, gỡ từ trong app
- [ ] Sau khi cài đè chỉ còn đúng một tiến trình và một lối tắt mỗi nơi
- [ ] GitHub build, test, cài và gỡ đạt cả ba hệ; hệ nào chưa mở xem trên máy thật thì nói rõ
- [ ] Cập nhật thật từ bản cũ lên bản mới qua GitHub (khi đã có kho)
- [ ] Đã tăng phiên bản, đã dọn `target/` và tệp thừa, mỗi hệ chỉ giao một file

Báo lại ngắn: làm được gì, đã thử gì, chưa thử gì. File chưa ký số thì Windows có thể hiện cảnh báo SmartScreen, macOS chặn ở lần mở đầu; nói trước cho người dùng.
