# Ba cách build

| | 1. GitHub | 2. Microsoft | 3. Rust GNU |
|---|---|---|---|
| Phải tải về máy | không | vài GB | khoảng 150 MB |
| Cần mạng | mỗi lần build | chỉ lúc cài | chỉ lúc cài |
| Tốc độ | vài phút | vài giây tới một phút | vài giây tới một phút |
| Gửi cho người khác | được | được | chỉ để thử |

Máy đã có Rust và Visual Studio Build Tools thì dùng cách 2. Còn lại dùng cách 1. Cả ba chỉ dành cho người viết app; người dùng chỉ mở file exe.

## 1. GitHub tự build

Có sẵn trong `.github/workflows/build.yml`, không cần sửa.
1. Đẩy mã lên kho GitHub. Kho công khai thì miễn phí.
2. Vào tab **Actions**, mở lần chạy mới nhất, tải `<tên>-Setup` ở mục Artifacts, giải nén ra file exe.
3. Phát hành cho mọi người: tăng `version` trong `Cargo.toml`, đẩy tag `v<version>`. File exe tự lên mục Releases và app đã cài tự cập nhật theo.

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

## Hệ điều hành khác

`win.rs`, `install.rs`, `ui/os.rs` và phần mạng, lưu khoá viết riêng cho Windows. Muốn có bản macOS hay Linux thì tách lớp hệ điều hành như mục 5 của `SKILL.md`, viết phần tương ứng cho hệ đó, rồi thêm máy `macos-latest`, `ubuntu-latest` vào workflow.
