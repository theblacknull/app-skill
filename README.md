# app-skill

Skill cho Claude Code: làm app Windows hoàn toàn bằng Rust, không thư viện ngoài, tối giản theo nguyên lý gốc.

App làm ra có:
- Giao diện tự vẽ bằng Rust trên CPU, Dark và Light, 4 ngôn ngữ Anh, Trung, Nga, Việt
- Một file exe bấm là cài, tự đè bản cũ, tự cập nhật qua GitHub, gỡ sạch
- Bộ test chung: tốc độ, RAM, CPU, rò bộ nhớ, dữ liệu hỏng

## Cài

```powershell
git clone https://github.com/theblacknull/app-skill
New-Item -ItemType Directory -Force "$HOME\.claude\skills" | Out-Null
Copy-Item -Recurse -Force app-skill\rust-goc "$HOME\.claude\skills\"
```

## Dùng

Trong Claude Code gõ `/rust-goc` rồi nói app cần làm gì.

Cần Windows, Rust (MSVC) và Windows SDK.

## Cấu trúc

| Thư mục | Nội dung |
|---|---|
| `rust-goc/SKILL.md` | Quy tắc và các bước làm |
| `rust-goc/tham-khao/` | Cách vẽ, kiểm tra, an toàn, kinh nghiệm |
| `rust-goc/manh/` | Mã Rust chạy được ngay, làm điểm khởi đầu |
