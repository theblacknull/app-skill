# Vẽ giao diện bằng Rust

Hướng dẫn chung cho mọi hình, từ đơn giản tới phức tạp. Phần 1 là cách nghĩ và kỹ thuật, dùng cho app nào cũng được. Phần 2 là mã có sẵn trong `manh/`, dùng, sửa hay bỏ tùy app.

# Phần 1. Cách vẽ

## Nguyên lý

Màn hình là một mảng điểm ảnh. Vẽ một hình là trả lời hai câu cho từng điểm: **hình che điểm này bao nhiêu phần** (độ phủ, 0 tới 1) và **chỗ đó màu gì**. Rồi trộn: `mới = màu * phủ + cũ * (1 - phủ)`. Mọi hình đều quy về hai câu này, nên đổi cách tính độ phủ thì ra hình khác, đổi cách tính màu thì ra chất liệu khác.

## Vẽ một thứ phức tạp

1. **Nhìn mẫu và tách lớp**, từ sau ra trước. Mỗi lớp là một hình có một kiểu tô.
2. **Đặt hệ toạ độ riêng** cho từng phần, gốc ở chỗ nó xoay hoặc gắn vào. Phần con đi theo phần cha.
3. **Chọn kỹ thuật** cho từng lớp theo bảng dưới.
4. **Đưa số thay đổi được ra ngoài**: cỡ, màu, góc, tiến độ là tham số. Một hàm vẽ được mọi trạng thái.
5. **Vẽ thô trước**, đúng khối và tỉ lệ, rồi mới thêm chi tiết.
6. **So với mẫu**: xếp hai ảnh cạnh nhau, phóng to, sửa từng chỗ lệch.
7. **Đo thời gian**, chậm thì tối ưu theo mục Nhanh.

## Chọn kỹ thuật

| Cần vẽ | Cách làm |
|---|---|
| Khung, tròn, viên thuốc, vòng | Khoảng cách tới mép: phủ = `clamp(0.5 - d, 0, 1)` |
| Hình bất kỳ, chữ, logo, SVG | Chia đường cong thành đoạn thẳng, tính diện tích che trong từng ô |
| Nét, đường biểu đồ, chữ ký | Khoảng cách tới đoạn gần nhất, trừ nửa bề dày |
| Hợp, khoét, giao hai hình | Với khoảng cách: `min(a,b)`, `max(a,-b)`, `max(a,b)`. Với độ phủ: nhân mặt nạ |
| Hai khối dính mềm vào nhau | `min` làm mượt giữa hai khoảng cách |
| Chuyển màu thẳng, tròn, quét góc | Màu theo vị trí: hình chiếu, khoảng cách tới tâm, `atan2` |
| Hoạ tiết, vân, hạt | Màu theo công thức của toạ độ, số giả ngẫu nhiên có hạt giống cố định |
| Ảnh trong hình bất kỳ | Lấy màu từ ảnh, phủ từ hình |
| Bóng, phát sáng | Khoảng cách tới mép làm mềm; hình bất kỳ thì làm nhoè độ phủ |
| Làm nhoè | Trung bình trượt ngang rồi dọc, lặp ba lần, thời gian không phụ thuộc độ nhoè |
| Kính mờ | Chép vùng phía sau, thu nhỏ, làm nhoè, phủ màu mỏng |
| Xoay, phóng, nghiêng, phối cảnh | Nhân ma trận lên điểm trước khi vẽ, không xoay ảnh đã vẽ |
| Khối 3D đơn giản | Chiếu điểm lên mặt phẳng, xếp mặt từ xa tới gần, tô theo góc với ánh sáng |
| Nhân vật cử động | Tư thế là bộ số của từng khớp, pha giữa các tư thế rồi vẽ |
| Hình này biến thành hình kia | Hai đường có cùng số điểm, pha từng điểm |
| Biểu đồ lớn, dữ liệu dày | Gộp dữ liệu theo cột điểm ảnh (nhỏ nhất, lớn nhất) trước khi vẽ |
| Bảng vẽ phóng to được | Lưu hình dạng vector, chỉ vẽ vật nằm trong khung nhìn |

Bóng, nhoè, chuyển màu là công cụ, không phải thứ phải có. Thiết kế phẳng thì bỏ hết.

## Chuyển động

- Mọi thứ là hàm của thời gian: `vẽ(t)`. Không cộng dồn theo số khung hình, máy chậm vẫn đúng tốc độ.
- Giao diện: ra nhanh, dừng êm. Kéo thả: theo tay ngay, thả ra thì dùng lò xo.
- Đang chạy mà đổi đích thì đi tiếp từ vị trí hiện tại, không giật về đầu.
- Đứng yên thì ngừng vẽ.

## Bấm trúng hình

Hình chữ nhật thì so khung. Hình bất kỳ thì dùng chính công thức khoảng cách, hoặc đếm số lần tia ngang cắt đường viền. Xét từ lớp trên xuống. Hình đang xoay thì đổi điểm chuột về hệ toạ độ của nó.

**Giữ chuột khi kéo.** Nhấn vào đâu thì phần đó nhận mọi thao tác tới khi nhả, dù chuột ra ngoài khung hay ngoài cửa sổ (`SetCapture`). Lúc đó phần khác không sáng lên. Mất giữa chừng (`WM_CAPTURECHANGED`, chuyển sang app khác, phần đó bị tắt) thì huỷ thao tác, không tính là đã bấm.

## Mịn và đúng màu

- Màu nhân sẵn độ trong trước khi trộn và trước khi đưa lên cửa sổ trong suốt.
- Tính theo điểm ảnh thật của màn hình, không vẽ nhỏ rồi phóng lên.
- Đường mảnh thẳng thì đặt khớp vào ô điểm ảnh cho sắc. Thứ đang chuyển động thì để vị trí lẻ cho mượt.
- Hai hình chung một mép thì vẽ chồng nhẹ lên nhau, tránh hở viền sáng.
- Chuyển màu rộng bị sọc thì cộng thêm nhiễu rất nhỏ.

## Thứ tự mỗi khung

**Thao tác → đổi dữ liệu → xếp chỗ → vẽ**, luôn đúng thứ tự đó.
- Vẽ chỉ đọc dữ liệu. Vẽ hai lần hay bỏ một lần thì kết quả vẫn như cũ.
- Xếp chỗ xong thì xét lại chuột đang nằm trên phần nào, vì các phần có thể vừa dời.
- Bước sau làm bước trước phải chạy lại thì giới hạn số lần, còn thừa để khung sau.
- Con trỏ nhấp nháy, chú thích hiện chậm: hẹn giờ rồi vẽ một lần, không vẽ liên tục để chờ.

## Nhanh

Theo thứ tự, dừng khi đã đủ nhanh:
1. Không vẽ thứ không đổi, thứ bị che, thứ ngoài màn hình.
2. Giữ lại kết quả đứng yên thành ảnh. Mỗi bộ đệm đều có giới hạn.
3. Chỉ vẽ lại vùng thay đổi.
4. Ruột hình tô thẳng cả hàng, chỉ tính độ phủ ở mép.
5. Số nguyên thay số thực, dùng lại bộ nhớ, không cấp phát trong lúc vẽ.
6. Chia hàng ngang cho nhiều nhân, rồi AVX2.
7. Đo rồi vẫn không đủ mới nghĩ tới card đồ họa.

### Danh sách dài và cuộn

- Chỉ xếp chỗ và vẽ các dòng đang nhìn thấy, thêm vài dòng trên dưới. Dòng ra khỏi màn hình thì nhả chữ và ảnh đã dựng.
- Dòng cao bằng nhau thì tính thẳng ra dòng đầu tiên. Cao khác nhau thì ước lượng trước, đo khi hiện ra, và giữ yên dòng đang xem khi chiều cao phía trên thay đổi.
- Cuộn chỉ đổi độ dời, không ngắt dòng hay tính lại bố cục. Vẽ bằng khung cắt cộng độ dời. Điểm ảnh còn dùng được thì dời đi, chỉ vẽ dải mới lộ ra.

### Chỉ vẽ lại phần thay đổi

App nhỏ vẽ lại cả cửa sổ vẫn đủ nhanh. Khi một lần vẽ vượt 8 ms, hoặc màn hình có nhiều phần, thì làm thế này:
1. Mỗi phần giữ khung của nó và hai cờ: **cần vẽ** (đổi màu, chữ) và **cần xếp lại** (đổi kích thước). Đổi màu thì không xếp lại.
2. Phần nào đổi thì ghi lại khung cũ và khung mới, tính cả bóng và viền tràn ra ngoài.
3. Gộp các khung đó thành một hoặc vài vùng. Vùng gộp quá nửa cửa sổ thì vẽ lại hết cho đơn giản.
4. Đặt khung cắt bằng vùng đó, xoá nền trong vùng, rồi vẽ mọi phần chạm vào nó theo đúng thứ tự từ dưới lên. Phần không chạm thì bỏ qua.
5. Chỉ đưa vùng đó lên màn hình. Không có gì đổi thì không vẽ, CPU về gần 0.

Đổi cỡ cửa sổ, tỉ lệ màn hình, sáng tối hay ngôn ngữ thì vẽ lại tất cả.

Kiểm: cùng một trạng thái, ảnh vẽ từng phần phải giống từng điểm ảnh với ảnh vẽ lại từ đầu. Thử với chuỗi thao tác ngẫu nhiên. Lệch là quên ghi một khung.

Mốc: chuyển động mượt cần dưới 16 ms mỗi khung ở 60 Hz, nên giữ phần vẽ dưới 8 ms.

## Kỹ thuật chưa có

Tìm nơi làm tốt nhất, đọc hiểu công thức, viết lại đúng phần cần, so ảnh với bản gốc rồi xoá bản tải về. Kỹ thuật mới viết thành một hàm riêng, có test, để dùng lại.

# Phần 2. Mã có sẵn trong `manh/src/ui/`

Khung chạy được ngay, có sẵn một màn hình ví dụ. Thay kiểu dáng thì sửa `theme.rs` và `kit.rs`; app khác hẳn (trò chơi, bảng vẽ, nhân vật trên màn hình) thì chỉ giữ `src/os/`, `pen.rs`, `font.rs` và viết phần còn lại theo ý mình.

## Các lớp

| Tệp | Việc | Khi nào sửa |
|---|---|---|
| `app.rs` | Các màn hình, trạng thái, xử lý bấm | Luôn sửa. Thay `home`, thêm phần riêng vào đầu `options` |
| `kit.rs` | Phần tử dùng chung: `card`, `row`, `rule`, `toggle`, `choice`, `menu`, `icon`, `sheet` | Cần loại phần tử mới |
| `theme.rs` | Màu Dark và Light | Đổi màu nhấn của app |
| `lang.rs` | Mọi chữ, đủ 4 thứ tiếng | Thêm chữ |
| `geom.rs` | Khung `R`, cỡ chữ, đọc SVG, biểu tượng | Thêm biểu tượng (nét 24x24) vào `ICONS` |
| `canvas.rs` | Vẽ hình lên ảnh | Hiếm |
| `pen.rs` | Bút vẽ vector tự do | Hiếm |
| `font.rs` | Đọc phông, dàn chữ | Hiếm |
| `src/os/` | Cửa sổ, chuột, phím, ô nhập của từng hệ | Hiếm |

Lớp trên chỉ gọi lớp dưới. Màn hình không gọi thẳng `canvas` để vẽ lại thứ `kit` đã có.

## Một lần vẽ

1. Có việc xảy ra (bấm, gõ, rê chuột vào nút, kết quả từ `engine`) thì `os` gọi `App::paint`.
2. `paint` xoá ảnh, vẽ từ dưới lên: nền, trang chính, trang cài đặt, bảng xác nhận.
3. Vẽ tới đâu ghi vùng bấm `zones` tới đó, nên hình và chỗ bấm không bao giờ lệch.
4. `finish` bo góc cửa sổ và lót bóng.
5. Còn thứ đang trượt thì trả `Some(10)` để vẽ tiếp, đứng yên thì trả `None` và CPU về 0.

Kéo cửa sổ chỉ đổi vị trí, không vẽ lại.

## Thêm một màn hình hay một hàng

Ví dụ thêm công tắc "Âm thanh" vào cài đặt:
1. `lang.rs`: `pub const SOUND: T = ["Sound", "声音", "Звук", "Âm thanh"];`
2. `Act`: thêm `Sound`. `App`: thêm `sound: bool`, đọc từ `cfg` trong `new`, ghi trong `config`.
3. `options`, thêm một dòng vào thẻ: `u.toggle(row(0), t(lang::SOUND), "sound", self.sound, Act::Sound); u.rule(row(0));`, các dòng sau tăng số thứ tự, thẻ cao thêm 50.
4. `act`: `Act::Sound => { self.sound ^= true; self.keep() }`
5. Chạy `cargo test`, mở ảnh trong `target/` xem.

Mục có nhiều lựa chọn: `u.choice(row(n), tên, lựa chọn đang dùng, Act::Open("ten"))`, rồi cuối `options` gọi `u.menu(...)` như mục ngôn ngữ. Danh sách dài tự cuộn, thiếu chỗ thì tự mở lên trên.

Màn hình mới: thêm một hàm như `options`, một giá trị trượt `u.m.go("ten", ...)`, và vẽ sau trang nằm dưới nó. Trang bị che phải đặt `u.live = false`.

## Lệnh vẽ của `canvas`

| Lệnh | Dùng cho |
|---|---|
| `fill(r, bo, màu)` | Khung đặc, mép luôn sắc |
| `slide(r, bo, màu)` | Như `fill` nhưng nhận vị trí lẻ, cho thứ đang trượt |
| `gradient(r, bo, trên, dưới)` | Tô chuyển màu dọc |
| `frame(r, bo, dày, màu)` | Viền |
| `shadow(r, bo, nhoè, màu)` | Bóng, gọi trước khi vẽ khung |
| `icon(tên, cỡ, r, màu)` | Biểu tượng nét |
| `path(đường SVG, r, màu)` | Hình vector đặc, có lỗ thủng được |
| `stamp(bút, x, y)` | Dán hình của `Pen` |
| `image(điểm, w, h, r, bo)` | Ảnh. Thu nhỏ quá một nửa thì thu sẵn trước cho mịn |
| `line(chữ, cỡ, r, side, màu)` | Một dòng, dài quá thì "…" |
| `lay` rồi `draw` | Nhiều dòng, cần biết cao bao nhiêu |
| `clip`, `unclip` | Chỉ vẽ trong vùng, dùng cho danh sách cuộn |

Toạ độ theo 96 dpi, màu `0xAARRGGBB`. `canvas.at` dời cả trang khi trượt.

## Bút vẽ tự do `pen.rs`

`pen.rs` là bút vẽ của Pet Galoa, đã vẽ khớp bản web. Dùng khi hình có đường cong, xoay hay chuyển động; giao diện thường thì dùng `canvas` cho nhanh.

```rust
let mut p = Pen::new((64.0 * s) as usize, (64.0 * s) as usize);   // điểm ảnh thật
p.save(); p.scale(s as f64); p.translate(32., 32.); p.rotate(0.2);
p.begin(); p.mv(-20., 10.); p.bez(-20., -20., 20., -20., 20., 10.); p.close();
p.fill(0x111111, 1.); p.stroke(0xffffff, 2.);
p.restore();
u.c.stamp(&p, x, y);
```

- Lệnh: `mv`, `ln`, `quad`, `bez`, `arc`, `poly`, `close`; `fill`, `stroke`, `clip`, `shade`; `save`, `restore`, `translate`, `scale`, `rotate`, `alpha`.
- `shade(|x, y| (màu, độ đậm))` tô theo công thức bất kỳ: chuyển màu tròn, hoạ tiết, ánh sáng, ảnh trong hình.
- Ví dụ nhân vật, vẽ từ sau ra trước: bóng, viền nhãn dán, thân, chi tiết. Viền trắng quanh nhân vật: `stroke` dày màu trắng trước, rồi `fill` thân lên.
- Hình đứng yên thì giữ lại `Pen`, chỉ vẽ lại khi cỡ hoặc màu đổi. Hình chuyển động thì dùng lại một `Pen` và `clear()`, không tạo mới mỗi lần.
- Chuyển từ web hay thư viện sang: giữ nguyên công thức và số liệu, xếp ảnh hai bản cạnh nhau để so như `so-sanh-web-rust.png` của Pet.

## Cách tính trong mã

- **Khung, bóng, nét**: tính khoảng cách từ tâm điểm ảnh tới mép; độ phủ là `clamp(0.5 - khoảng cách, 0, 1)`. Ruột tô thẳng, chỉ tính ở mép và góc nên nhanh.
- **Chữ và hình đặc**: tính đúng diện tích mỗi cạnh che trong từng ô, cộng ngang ra độ phủ. Không lấy mẫu nhiều lần.
- **Màu** nhân sẵn độ trong, trộn hai kênh một lúc bằng số nguyên.

## Chữ

- Lấy phông của máy, danh sách ở `font_files` của từng hệ. Trên Windows: Segoe UI cho Anh, Nga, Việt; Microsoft YaHei cho Trung; thiếu nữa thì phông ký hiệu và emoji (một màu). Phông sau chỉ mở khi phông trước thiếu chữ.
- Tệp phông được ánh xạ, không đọc hết vào RAM. Không chép phông của hệ điều hành vào app.
- Khuôn chữ cất lại, tối đa 3000. Vị trí ngang chia bốn phần mỗi điểm ảnh để chữ cách đều.
- Chữ Trung ngắt dòng ở mọi chữ, trừ trước dấu câu.
- Chưa có: chữ viết từ phải sang trái, emoji nhiều màu, chỉnh khoảng cách từng cặp chữ. App cần thì viết thêm trong `font.rs`.
- Danh sách dài (trên khoảng 100 mục): cất `Lay` theo mục, chỉ dàn lại khi chữ hoặc bề rộng đổi.

## Chuyển động

`u.m.go("tên", đích)` trả về giá trị lúc này và tự tiến tới đích trong khoảng 0,2 giây. Đặt tên riêng cho mỗi thứ chuyển động. Không tạo đồng hồ hay luồng riêng.

## Ô nhập

Windows dùng ô EDIT đặt khớp lên khung tự vẽ, macOS và Linux dùng ô tự vẽ ở `src/os/unix/edit.rs`; app gọi như nhau. `App.place` là chỗ của ô, `None` là ẩn. Màu đổi theo giao diện qua `edit.tone`. Trên Windows chỉ ô này không tự vẽ, vì bộ gõ tiếng Việt và tiếng Trung cần nó.

## Kích thước mặc định

Đổi được theo thiết kế của app.

Cửa sổ bo 16, thẻ bo 14, lề 16, giữa các thẻ 12–16, hàng cao 50, chữ thường 15, tiêu đề 17–20, công tắc 51x31. Chữ phụ chỉ dùng khi thật cần.

## Kiểm tra

Xem ảnh xong thì xoá `target/`.

- `draws_every_screen` vẽ mọi màn hình ra `target/*.bmp`: sáng, tối, 4 thứ tiếng, tỉ lệ 100% và 150%. Mở ra xem thật. Màn hình mới thì thêm vào test này.
- Test cũng chặn chữ dài tràn khung. Thêm nhãn mới vào danh sách trong test.
- `cargo test --release speed -- --nocapture` đo thời gian vẽ. Các bài test khác: `kiem-tra.md`.

Số đo của khung này: vẽ hết cửa sổ 0,8 ms ở 100%, 1,8 ms ở 150%, 3 ms ở 200%. RAM riêng khoảng 4 MB. Exe 0,6 MB. Đứng yên CPU bằng 0.
