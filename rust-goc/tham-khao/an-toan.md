# Chốt thêm khi app có rủi ro riêng

Chỉ làm mục app thật sự cần. Mỗi chốt là một hàm duy nhất, mọi chỗ khác phải đi qua nó, kèm test thử tấn công.

- **Đọc tệp lạ**: đọc bằng `get(a..b)`, kiểm độ dài trước khi cấp bộ nhớ, giới hạn độ lồng nhau. Test bằng dữ liệu cụt và dữ liệu ngẫu nhiên: phải trả lỗi, không sập.
- **Ghi theo tên từ ngoài, giải nén**: một hàm nhận tên, trả đường dẫn. Từ chối `..`, đường dẫn tuyệt đối, `:`, tên như `CON`; `canonicalize` thư mục cha rồi kiểm vẫn nằm trong thư mục cho phép.
- **Chạy lệnh**: exe theo đường dẫn đầy đủ, từng tham số qua `Command::arg`. Không ghép chuỗi vào `cmd /c`, PowerShell hay `sh -c`.
- **Mở liên kết**: chỉ cho `https://` vào lệnh mở của máy (`ShellExecuteW`, `open`, `xdg-open`).
- **Mở cổng**: chỉ nghe `127.0.0.1`, đòi mã ngẫu nhiên mỗi lần chạy, kiểm `Host` và `Origin`.
- **AI dùng công cụ**: chữ AI trả về là dữ liệu. Việc người dùng đã bảo thì làm luôn. Chỉ hỏi khi AI tự ý muốn xoá hẳn, gửi đi hoặc tiêu tiền.
- **Máy chủ riêng**: kiểm quyền từng yêu cầu ở máy chủ. Băm mật khẩu bằng PBKDF2 của hệ điều hành (Windows: `BCryptDeriveKeyPBKDF2`), muối riêng, từ 600.000 vòng SHA-256. Giới hạn số lần thử.
