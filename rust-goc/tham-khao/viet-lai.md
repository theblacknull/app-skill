# Viết lại app đã có

Dùng khi chuyển app Electron, Python, web, C++ hoặc Rust kiểu cũ sang app chuẩn chạy cả ba hệ. Mục tiêu: người dùng mở bản mới lên không thấy mất gì.

Làm ở thư mục riêng. Không sửa, không xoá bản gốc cho tới bước 7.

## 1. Ghi lại bản gốc

Làm trước khi viết dòng mã nào, ghi vào một tệp tạm:
- **Tính năng**: từng nút, phím tắt, menu, tham số dòng lệnh, trạng thái lỗi. Đọc cả mã lẫn mở app ra bấm.
- **Dữ liệu**: tệp nào, ở đâu, kiểu gì. Bản mới phải đọc được. Tên app, thư mục dữ liệu, khoá đăng ký giữ nguyên để cài đè được.
- **Ảnh** từng màn hình: 100% và 150%, sáng và tối, lúc rỗng, lúc đầy, lúc lỗi.
- **Số đo**: thời gian mở, RAM, cỡ file.
- **Thư viện**: mỗi cái đang dùng để làm gì. Xếp loại: hệ điều hành có sẵn, tự viết phần cần, hay bỏ được.
- **Chỗ dính hệ điều hành**: tìm `windows`, `cfg(`, `extern`, `powershell`, `reg`, `APPDATA`, `C:\`, `.exe`.

Tính năng nào định bỏ thì hỏi người dùng. Không tự bỏ.

## 2. Chép `manh/`

Luôn bắt đầu từ `manh/`, kể cả khi bản gốc đã là Rust hay chỉ chạy Windows. Cửa sổ, ô nhập, cài đặt, ngôn ngữ, cài và gỡ, cập nhật đã có sẵn cho cả ba hệ: dùng của `manh/`, bỏ phần tương ứng của bản gốc.

Đổi `name`, `description`, biểu tượng. Lập bảng "tệp cũ → tệp mới" theo mục 5 của skill. Tệp vừa có luật vừa gọi hệ điều hành thì tách đôi.

## 3. Bổ sung `os`

Chỉ thêm những gì `manh/` chưa có, ví dụ micro, loa, khay hệ thống. Mỗi hàm thêm vào `src/os/mod.rs` và cả ba thư mục cùng lúc.

- Đặt tên theo việc, không theo cách làm: `copy_text`, không phải `set_clipboard_powershell`.
- Chữ khác nhau giữa các hệ (tên vỏ lệnh, xuống dòng, đuôi tệp) cũng là hằng số của `os`.
- Phép tính thuần như lịch, bảng mã, đường dẫn thì viết bằng Rust trong `engine`, không gọi hệ điều hành.
- `build.rs` báo chỗ nào thì chuyển chỗ đó, tới khi build được.
- Đẩy lên GitHub sớm để cả ba hệ cùng build, không đợi tới cuối. Kho chưa có hoặc người dùng chưa cho đẩy thì hỏi.

## 4. Chuyển `engine`

Chuyển từng phần, xong phần nào test phần đó. Có thuật toán thì lấy đầu vào và kết quả của bản gốc làm mẫu, so cho tới khi khớp.

App đang chạy đúng thì chuyển nguyên logic, không nhân tiện cải tiến. Muốn sửa gì thì sửa sau khi đã khớp bản gốc, để biết lỗi do đâu.

## 5. Chuyển `ui`

Người dùng muốn giống hệt: giữ đúng số đo, màu, phông, hình, chuyển động. Muốn làm mới: theo mục 3 của skill.

Vẽ lại bằng `src/ui/` của `manh/`, không mang bộ vẽ cũ theo. Nét chữ có thể lệch rất nhẹ so với bản gốc; đặt hai ảnh cạnh nhau cho người dùng xem trước khi thay.

## 6. So với bản gốc

- Chạy hai bản với dữ liệu tạm giống nhau, chụp từng màn hình rồi so. Vị trí, cỡ, màu phải khớp; chỉ nét chữ được lệch nhẹ.
- Đi hết danh sách tính năng ở bước 1, đánh dấu từng dòng.
- Mở bản mới bằng một bản sao dữ liệu thật của bản cũ.
- GitHub build, test, cài và gỡ đạt cả ba hệ.
- Đo lại các số ở bước 1. Chậm hơn hay nặng hơn thì sửa trước khi đi tiếp.

## 7. Thay bản cũ

Đủ bước 6 mới thay. Xem bản gốc có ai sửa thêm trong lúc mình làm không, có thì đưa vào trước. Giữ một bản sao tới khi người dùng xác nhận.

Sau đó mới thêm tính năng mới, mỗi lần một thứ.

Báo lại: tính năng nào đã khớp, cái gì khác bản gốc, cái gì chưa thử.
