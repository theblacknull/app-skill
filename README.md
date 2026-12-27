# app-skill

Skill cho Claude Code: làm app Windows, macOS, Linux hoàn toàn bằng Rust từ một bộ mã, không thư viện ngoài, tối giản theo nguyên lý gốc.

App làm theo skill có:
- Giao diện tự vẽ bằng Rust trên CPU, Dark và Light, 4 ngôn ngữ Anh, Trung, Nga, Việt
- Viết trên Windows, macOS và Linux dùng lại nguyên mã giao diện và xử lý
- Mỗi hệ một file mở là cài, tự đè bản cũ, tự cập nhật qua GitHub, gỡ sạch
- Bộ test chung: tốc độ, RAM, CPU, rò bộ nhớ, dữ liệu hỏng

## App mẫu: Galoa Bubble

Quả cầu nổi trên màn hình, bấm để chat với AI, nói chuyện trực tiếp bằng tiếng Việt. Khoảng 10.000 dòng Rust, **không dùng thư viện ngoài nào**, kể cả phần chạy mô hình nhận giọng và đọc.

![Bốn giao diện](anh/bon-giao-dien.png)

| Cài đặt | Lịch sử chat và quả cầu |
|---|---|
| ![Cài đặt](anh/cai-dat.png) | ![Lịch sử](anh/lich-su.png) |

### Số đo

| | Kết quả |
|---|---|
| File cài, gồm cả app | **4,4 MB**, một file exe |
| Mở app | **66 ms** |
| Tắt app | 12 ms |
| RAM riêng, chỉ có quả cầu | **5,5 MB** |
| RAM riêng, đang mở khung chat | **11 MB** |
| CPU, quả cầu đang chuyển động | 2,5% một nhân |
| Nhận giọng tiếng Việt (TinyASR, 35 MB) | nhanh gấp **53 lần** thời gian thực, nạp mô hình 93 ms |
| Đọc tiếng Việt (VieNeu v3 Turbo, 188 MB, 25 giọng) | nhanh gấp **2,5 lần** thời gian thực, có tiếng đầu tiên sau khoảng 0,45 giây |
| Bộ nhớ riêng cao nhất khi nhận giọng / khi đọc | 70 MB / 63 MB |
| Thư viện ngoài | **0** |

Đo ngày 27/12/2026 trên Ryzen 7 5800H, RAM 32 GB, Windows 11, chỉ dùng CPU. Mở app là số giữa của 7 lần. Giọng đo trên 6 câu, 15 giây tiếng; câu đầu tiên sau khi nạp chậm hơn, khoảng 0,9 giây. RAM chưa tính tiến trình của CLI AI (Claude, Codex) chạy kèm.

### Có gì

- Chat bằng Hermes (lõi trợ lý viết lại bằng Rust), Claude hoặc Codex
- 22 công cụ cho AI: lệnh, tệp, web, trình duyệt, đặt lịch, trí nhớ, kỹ năng
- Micro: nói tới đâu hiện chữ tới đó, có soát lại từ hay nhầm
- Live: nói chuyện như gọi điện, chen lời được, tiếng ồn không làm ngắt
- Nhận giọng và đọc chạy ngay trên máy, tiếng nói không gửi đi đâu

Tải [GaloaBubble-Setup.exe](app-mau/galoa-bubble/GaloaBubble-Setup.exe), mở lên là cài. File chưa ký số nên Windows có thể hiện cảnh báo SmartScreen. Hai mô hình giọng nói tự tải khi bật lần đầu. Mã nguồn: [app-mau/galoa-bubble](app-mau/galoa-bubble), nguồn mô hình và dữ liệu: [GHI-CONG.md](app-mau/galoa-bubble/GHI-CONG.md).

Mã theo đúng cấu trúc của skill: `src/ui` giao diện, `src/engine` xử lý, `src/os` phần riêng của hệ điều hành. Còn khác quy tắc ở vài chỗ: vẽ bằng Direct2D của Windows, chỉ có tiếng Việt, mới chạy Windows, chưa tự cập nhật. Khung mẫu trong `rust-goc/manh/` đã theo đủ quy tắc mới: tự vẽ trên CPU, exe 0,6 MB, RAM riêng 4 MB, mở trong khoảng 95 ms.

## Cài

```powershell
git clone https://github.com/theblacknull/app-skill
New-Item -ItemType Directory -Force "$HOME\.claude\skills" | Out-Null
Copy-Item -Recurse -Force app-skill\rust-goc "$HOME\.claude\skills\"
```

## Dùng

Trong Claude Code gõ `/rust-goc` rồi nói app cần làm gì. Có app cũ muốn viết lại thì chỉ thư mục của app đó; các bước ở [viet-lai.md](rust-goc/tham-khao/viet-lai.md).

Người dùng app chỉ cần mở file cài, không phải tải công cụ gì.

| Hệ | Yêu cầu | Đã thử |
|---|---|---|
| Windows | 10 trở lên, 64-bit | Bộ test đầy đủ trên máy thật |
| Linux | 64-bit, X11 hoặc XWayland, `curl` | Test, cài, gõ, gỡ trong máy ảo; chưa thử bộ gõ tiếng Việt |
| macOS | 11 trở lên, chip Apple hoặc Intel | Test, cài và gỡ tự động trên GitHub; chưa có người dùng thử |

macOS chặn app chưa ký ở lần mở đầu, cách cho phép có trong `build.md`.

## Build app

| Cách | Phải tải về máy | Dùng khi |
|---|---|---|
| **1. GitHub tự build** | không gì cả | Mặc định: đẩy mã lên, tải về file cài cho cả ba hệ |
| **2. Microsoft (MSVC)** | vài GB | Máy đã có Visual Studio Build Tools, build trong vài giây |
| **3. Rust GNU** | khoảng 150 MB | Viết và thử trên máy, không cần Visual Studio |

Lệnh từng cách: [rust-goc/tham-khao/build.md](rust-goc/tham-khao/build.md).

## Cấu trúc

| Thư mục | Nội dung |
|---|---|
| `rust-goc/SKILL.md` | Quy tắc và các bước làm |
| `rust-goc/tham-khao/` | Cách vẽ, kiểm tra, an toàn, kinh nghiệm |
| `rust-goc/manh/` | Mã Rust chạy được ngay, làm điểm khởi đầu |
| `app-mau/galoa-bubble/` | App mẫu: mã nguồn đầy đủ và file cài |
