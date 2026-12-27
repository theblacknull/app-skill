# Ba cách build

| | 1. GitHub | 2. Microsoft | 3. Rust GNU |
|---|---|---|---|
| Phải tải về máy | không | vài GB | khoảng 150 MB |
| Cần mạng | mỗi lần build | chỉ lúc cài | chỉ lúc cài |
| Tốc độ | vài phút | vài giây tới một phút | vài giây tới một phút |
| Build cho hệ nào | Windows, macOS, Linux | Windows | Windows |
| Gửi cho người khác | được | được | chỉ để thử |

Máy đã có Rust và Visual Studio Build Tools thì dùng cách 2. Còn lại dùng cách 1. Cả ba chỉ dành cho người viết app; người dùng chỉ mở file cài.

## 1. GitHub tự build

Có sẵn trong `.github/workflows/build.yml`, không cần sửa.
1. Đẩy mã lên kho GitHub. Kho công khai thì miễn phí.
2. Vào tab **Actions**, mở lần chạy mới nhất, tải file của hệ cần dùng ở mục Artifacts. GitHub bọc thêm một lớp zip bên ngoài.
3. Phát hành cho mọi người: tăng `version` trong `Cargo.toml`, đẩy tag `v<version>`. Ba file cài tự lên mục Releases và app đã cài tự cập nhật theo.

GitHub chạy test, cài thử và gỡ thử trên máy sạch trước khi đưa file ra. Bước nào hỏng thì không có file.

## 2. Microsoft (MSVC)

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--passive --add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 --add Microsoft.VisualStudio.Component.Windows11SDK.26100"
winget install Rustlang.Rustup
cargo build --release
```

## 3. Rust GNU, không cần Visual Studio

```powershell
Invoke-WebRequest https://win.rustup.rs/x86_64 -OutFile rustup-init.exe
.\rustup-init.exe -y --default-host x86_64-pc-windows-gnu --profile minimal
cargo build --release
```

Bản này không có biểu tượng, phiên bản, và không có lớp chặn DLL giả cạnh bộ cài. Dùng để viết và thử; file gửi đi thì build bằng cách 1 hoặc 2.

Cách 2 và 3: mở lại cửa sổ lệnh sau khi cài Rust. File ra ở `target\release\<tên>.exe`, đổi tên thành `<Tên>-Setup.exe` rồi xoá `target\`.

## macOS và Linux

Cách 1 build cả ba hệ trong một lần đẩy mã:

| File | Người dùng làm gì |
|---|---|
| `<tên>-Setup.exe` | Mở lên |
| `<tên>-macos.zip` | Mở zip, mở app. Chạy cả chip Apple và Intel |
| `<tên>-linux.tar.gz` | Giải nén, mở file bên trong |

- macOS chặn app chưa ký của Apple ở lần mở đầu: vào **Cài đặt hệ thống → Quyền riêng tư & Bảo mật → Vẫn mở**. Muốn hết cảnh báo thì cần tài khoản Apple Developer trả phí.
- Linux cần X11 hoặc XWayland (hầu hết máy có sẵn) và gói `curl`. Chữ Trung cần phông WenQuanYi hoặc Droid Fallback; app chưa đọc được Noto CJK. Khoá bí mật chỉ có quyền tệp che chở.
- Tệp cài của Linux tải bằng trình duyệt có thể mất quyền chạy nếu không nằm trong `.tar.gz`, nên giữ nguyên gói này.
