# Kiểm tra app

Ba lớp: bài chung có sẵn trong `manh/`, bài riêng cho tính năng của app, và vài việc phải thử bằng tay.

```
cargo test
cargo test --release speed -- --nocapture
cargo test --release --test app -- --ignored --nocapture
```

Lệnh đầu chạy sau mỗi lần sửa. Hai lệnh sau chạy trước khi giao. Lệnh cuối mở cửa sổ thật khoảng 10 giây, dùng dữ liệu tạm, và từ chối chạy khi app đang mở. Xong thì xoá `target/`.

`tests/app.rs` chỉ chạy trên Windows. macOS và Linux có `cargo test` và bài cài thử, gỡ thử trên GitHub.

## Bài chung

| Bài | Kiểm gì | Mức mặc định | Ở đâu |
|---|---|---|---|
| Tốc độ mở | Từ lúc chạy tới khi cửa sổ trả lời, lấy lần giữa của 5 lần | 500 ms | `tests/app.rs` |
| Tốc độ vẽ | Vẽ hết cửa sổ ở 100%, 150%, 200% | 8 ms | `speed` |
| RAM | RAM riêng khi đứng yên | 30 MB | `tests/app.rs` |
| Rò bộ nhớ | RAM, handle, GDI sau khi dùng nhiều | thêm 1 MB, 5 cái | `tests/app.rs` |
| CPU | Đứng yên 3 giây | 0,5% một nhân | `tests/app.rs` |
| Không đơ | Cửa sổ vẫn trả lời khi rê chuột, cuộn, Tab liên tục | 1 giây | `tests/app.rs` |
| Một bản | Mở bản hai thì bản đầu nhường | còn 1 tiến trình | `tests/app.rs` |
| Tắt | Tắt êm, có lưu cấu hình | 2 giây | `tests/app.rs` |
| File exe | Cỡ file, chỉ cần DLL có sẵn trong Windows | 5 MB | `tests/app.rs` |
| Cấu hình hỏng | Tệp rỗng, bị cắt, sai kiểu, cửa sổ ở ngoài màn hình | vẫn mở | cả hai nơi |
| Bấm loạn | 400 thao tác ngẫu nhiên, đổi tỉ lệ giữa chừng | không sập | `survives_random_use` |
| Chữ lạ | Rất dài, emoji, dấu tổ hợp, ký tự điều khiển | không sập, không tràn | `survives_odd_text` |
| Màu | Chữ đủ rõ trên nền Dark và Light | 7:1, chữ phụ 3:1 | `readable_colours` |
| Hình | Mọi màn hình, 4 ngôn ngữ, 2 giao diện | xem ảnh | `draws_every_screen` |
| Dữ liệu hỏng | JSON sai ngẫu nhiên, lồng rất sâu | không sập | `survives_garbage` |
| Mất mạng | Trả lỗi, không treo | 15 giây | `survives_no_network` |

Mức nằm ở đầu `tests/app.rs`. Chỉnh theo app ngay từ đầu, ghi lý do cạnh số. Không nới mức chỉ để bài đạt: tìm nguyên nhân trước, có thể app sai, cũng có thể cách đo sai.

## Bài riêng của app

Mỗi tính năng cần ít nhất: một ca đúng, một ca biên (rỗng, một phần tử, lớn nhất), một ca hỏng. Sửa lỗi nào thì viết bài bắt được lỗi đó trước rồi mới sửa. Thêm theo loại app:

| App có | Kiểm thêm |
|---|---|
| Giao diện đã chốt | So với ảnh chuẩn, xem dưới |
| Danh sách, dữ liệu lớn | 100.000 mục: tốc độ mở, cuộn, tìm và RAM |
| Đọc, ghi tệp | Tệp rỗng, rất lớn, bị khoá, tên có dấu; tắt giữa chừng không mất bản cũ |
| Mạng | Mất mạng, chậm, đứt giữa chừng, trả về sai; huỷ được |
| Mô hình AI, âm thanh, ảnh | Khớp kết quả bản gốc, thời gian xử lý, RAM cao nhất, nhả RAM sau khi dùng |
| Phần viết lại từ thư viện | So từng bước với mẫu đã lưu của bản gốc |
| Chuyển động, trò chơi | Khung chậm nhất, không chỉ trung bình |
| Chạy lâu, chạy nền | Để chạy vài giờ, RAM và handle không tăng dần |
| Nhiều luồng | Lặp lại nhiều lần, đóng app khi đang xử lý dở |
| Máy chủ | Nhiều kết nối cùng lúc, yêu cầu quá lớn, kết nối bỏ dở |

## So với ảnh chuẩn

Khi giao diện đã chốt, lưu mỗi màn hình một ảnh vào `tests/anh/`. Bài test vẽ lại đúng trạng thái đó rồi so từng điểm ảnh.
- Cố định mọi thứ có thể đổi: cỡ, tỉ lệ, ngôn ngữ, giờ, chuyển động đã dừng, một phông đi kèm app. Phông của máy khác nhau thì ảnh khác nhau.
- Lệch thì báo hỏng và ghi ảnh mới cùng ảnh chỉ chỗ lệch vào `target/`.
- Chỉ thay ảnh chuẩn sau khi đã xem ảnh mới và thấy đúng ý. Không tự ghi đè để bài đạt.

## Viết bài test tốt

- Đo tốc độ và RAM ở bản release. Lấy số giữa của nhiều lần, xem cả lần chậm.
- Rò bộ nhớ: dùng một lượt cho đầy bộ đệm, ghi số, dùng tiếp nhiều hơn, so lại. Không so với lúc vừa mở.
- Ngẫu nhiên thì dùng hạt giống cố định để lặp lại được lỗi.
- Bài mới phải thử là nó bắt được lỗi: cố ý làm hỏng mã, thấy bài báo hỏng, rồi trả lại.
- Không đụng dữ liệu, tài khoản, bản app đang dùng. Dùng thư mục tạm và tự dọn, kể cả khi hỏng.
- Mỗi bài xong trong khoảng một phút. Bài chạy lâu thì `#[ignore]` và chạy riêng.
- Thêm test không được kéo thư viện vào.

## Thử bằng tay

Gõ tiếng Việt bằng bộ gõ thật, kéo cửa sổ giữa hai màn hình khác tỉ lệ, cài mới, cài đè khi app đang chạy, gỡ từ trong app, cài trên một máy khác, cập nhật từ GitHub.

## Báo kết quả

Một bảng ngắn: tên bài, số đo, mức. So với lần trước nếu có. Bài nào chưa chạy thì nói chưa chạy.
