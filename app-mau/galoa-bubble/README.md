# Galoa bubble

Quả cầu nổi trên màn hình: bấm để chat, kéo để dời, Esc để thu lại.

Trả lời bằng Hermes (mặc định), Claude hoặc Codex, chọn trong cài đặt. Cần cài và đăng nhập `claude` (Hermes và Claude) hoặc `codex`.

Hermes biết dùng máy tính (lệnh, tệp, web, trình duyệt, màn hình), nhớ lâu, tự học kỹ năng, tìm lại chuyện cũ, đặt lịch nhắc và giao việc cho trợ lý phụ. Trước khi làm gì có thể thay đổi máy, nó hỏi; trả lời "có", "luôn" hoặc "không". Gõ `/help` để xem lệnh. Cài xong thì cửa sổ lệnh cũng có `hermes` (`hermes help`).

Thêm cho Hermes, gõ trong cửa sổ lệnh:

- `hermes api setup`: chạy bằng API (Claude, OpenAI, OpenRouter, Ollama, LM Studio hoặc máy chủ khác) thay cho Claude Code. Về lại: `hermes provider claude`.
- `hermes remote ssh người@máy` hoặc `hermes remote docker tên`: lệnh và tệp chạy trên máy đó. SSH phải đăng nhập được bằng khoá. Về lại: `hermes remote off`.
- `hermes vault add trang.com` hoặc `hermes vault import tệp.csv`: cất tài khoản web để Hermes tự điền. Mật khẩu mã hoá theo tài khoản Windows, model không nhìn thấy, mỗi lần dùng đều hỏi.
Mở `GaloaBubble-Setup.exe`: tự cài, tạo lối tắt rồi mở khung chat (Windows 10 trở lên, 64-bit). Máy chưa có Claude Code thì bấm "Cài đặt ngay" trong khung chat.
Gỡ trong Settings > Apps. Thêm `--portable` để chạy mà không cài.

Micro: bấm rồi nói tiếng Việt, chữ hiện dần trong ô nhập; bấm lại để dừng, Enter để gửi. Chạy ngay trên máy; lần đầu tải mô hình 35 MB.

Live (nút tròn sóng âm, khi ô nhập trống): bấm rồi nói chuyện như gọi điện. Ngừng nói là Galoa trả lời bằng giọng; cứ nói chen vào để ngắt lời, hoặc bấm micro. Tiếng ồn và "ừ", "vâng" không làm Galoa ngắt. Bấm nút vuông để tắt. Nhận giọng và đọc ngay trên máy; lần đầu tải mô hình 188 MB.

Cài đặt (bánh răng): Poster, Live, giọng đọc (25 giọng), Theme (đổi cả giao diện), CLI (tự tìm Claude và Codex trên máy: chấm xanh là đã nối, vàng là chưa đăng nhập), gỡ cài đặt. Thoát: rê chuột lên quả cầu, bấm dấu x. Model chọn ngay cạnh micro. Mặc định Haiku 5.5.

Dấu cộng, kéo thả hoặc Ctrl+V: gửi kèm tệp, ảnh. Nút góc trái trên: lịch sử chat và chat mới, lưu ở `%APPDATA%\galoa-bubble\chats`.

Build: `cargo build --release` rồi đổi tên exe thành `GaloaBubble-Setup.exe`. Không dùng thư viện ngoài.

- `hermes/`: lõi Hermes, vừa là thư viện của bong bóng vừa là chương trình lệnh (`cargo build --release` trong đó để có riêng `hermes.exe`). Dữ liệu ở `%APPDATA%\galoa-bubble\hermes`. Viết lại từ đầu, theo thiết kế của Hermes Agent (MIT, © 2025 Nous Research).
- `src/ui/`: giao diện. `app.rs` khung chat, `app/settings.rs` cài đặt, `app/board.rs` bảng ảnh cạnh khung chat (kéo đi riêng được; bấm và kéo để sửa; chuột phải để lưu về máy), `orb.rs` quả cầu, `geom.rs` màu và biểu tượng, `thumb.rs` ảnh nhỏ.
- `src/engine/`: xử lý, không dính tới hệ điều hành.
  - `api.rs` gọi CLI. `config.rs` cài đặt. `chats.rs` lịch sử chat.
  - `photo.rs` plugin làm ảnh [theblacknull/poster](https://github.com/theblacknull/poster), tải về khi bật "Poster", nằm ở `%APPDATA%\galoa-bubble\plugin\poster` (sửa skill ở `skills\poster\SKILL.md` trong đó). `library` tìm mẫu theo nhãn trong kho tư liệu của plugin; hỏi "có mẫu nào về…" thì bày tối đa 6 mẫu. Ảnh lưu ở `Pictures\Galoa`.
  - `ear.rs` lượt nói và ngắt lời của live. `voice.rs` nhận giọng tiếng Việt, tự viết. Mô hình: TinyASR của Telegram (GPL-3.0), tải ở lần đầu.
  - `fix.rs` soát chữ sau khi nhận giọng. Bảng từ: `assets/sua-tu.txt`; từ riêng của mỗi máy: `%APPDATA%\galoa-bubble\sua-tu.txt`.
  - `say.rs` cắt câu và đọc. `phone.rs` đổi chữ ra phiên âm. `tts.rs` chạy mô hình, tự viết. Mô hình và giọng mẫu: VieNeu-TTS v3 Turbo của Phạm Nguyễn Ngọc Bảo (Apache-2.0), tải ở lần đầu.
- `src/os/`: phần riêng của hệ điều hành, danh sách ở `mod.rs`. Mới có `windows/`: cửa sổ, lớp vẽ, micro và loa, cài và gỡ. `hermes/src/os/` cũng vậy cho lõi Hermes.
- `build.rs` không cho build nếu mã riêng của Windows lọt ra ngoài `os/`.
