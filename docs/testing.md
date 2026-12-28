# Kiểm thử trước khi phát hành

[CI](../.github/workflows/ci.yml) chạy khi push hoặc mở PR. Trên Windows:

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked
```

Các bài Windows đánh dấu `ignored` có thể cần cửa sổ, dữ liệu thử hoặc thay đổi focus. Chọn từng bài theo [benchmark Windows](benchmark-windows.md). Để kiểm tra vùng chọn thật trên Windows, chạy riêng khi không dùng chuột:

```powershell
cargo test --locked -p keyra-windows native_caps_swipe -- --ignored
```

Bài này di chuyển con trỏ và gửi thao tác kéo qua SendInput vào cửa sổ EDIT tạm. Chạy trên màn hình 125% hoặc 150%; test mô phỏng hook không nhận biết DPI trong khi vòng lặp xử lý kéo dùng Per-Monitor V2. Ở 100% sai lệch tỷ lệ có thể bị che khuất. Điểm nhập cũ ở đầu tài liệu, điểm nhấn Caps nằm giữa từ trên dòng hai, và con trỏ đã di chuyển trước khi xử lý ARM. Kiểm tra cả hai chiều.

Trên Ubuntu chạy [GTK/AT-SPI dưới Xvfb và Node](../linux/README.md) cùng `cargo clippy -p keyra-linux --all-targets --locked -- -D warnings`.

| Thử trên desktop thật | Kết quả cần kiểm tra |
| --- | --- |
| Tìm `ch`, `vs`, tên tệp không dấu | Thử với lịch sử sạch và với truy vấn đã học. Enter chuyển cửa sổ, Ctrl + Enter yêu cầu mở mới. |
| Gỡ tệp khỏi launcher | Tệp gốc vẫn còn. |
| Mở Caps + F trên hộp thoại che nút | Không bấm xuyên lớp che; đổi cửa sổ khi đang quét không kích hoạt nhãn cũ. |
| Giữ Caps vuốt hai chiều trên chữ thường, link, terminal | Không mất chữ đầu, không mở link, không tự copy. |
| Cuộn rồi thả Caps, đổi cửa sổ | Dừng cuộn, trả lại phím ↑↓. |

Kiểm tra thêm DPI 100% và 150% trên Windows. Với Ubuntu cần GNOME 46 Wayland để thử Super + Space, đổi bộ gõ và khóa màn hình; Xvfb không chạy GNOME Shell.

Với Caps + F, chạy `cargo test --locked -p keyra-windows verify_hint_refresh -- --ignored` trên desktop rảnh. Bài thử di chuyển nút 170 px, kiểm tra nhãn cũ trong lúc chờ và mã sau khi cập nhật, không nhấp. Trên Ubuntu chạy thêm `node linux/test_drag.mjs` và kiểm tra AT-SPI ở trên. Thử thủ công với nội dung chat đang chạy: gõ một phần mã, chờ bố cục đổi rồi gõ tiếp. Nếu nhóm mục tiêu đã đổi, Keyra phải hủy phần nhập cũ.

Với kéo ngoài vùng chữ, chạy `cargo test --locked -p keyra-windows free_drag_needs_a_longer_swipe -- --ignored` trên desktop rảnh. Bài thử di chuyển con trỏ trên cửa sổ tạm, kiểm tra 8 pixel chưa nhấn và 20 pixel giữ nút trái, rồi nhả khi thả Caps. Thử thủ công trong Excel: chọn vùng ô, kéo góc điền và kéo viền vùng chọn.

Với màn Phím tắt, chạy `cargo test --locked -p keyra-windows shortcut_screen -- --ignored`. Bài thử không cần tiêu điểm: kiểm tra từ chối phím trùng, yêu cầu phím bổ trợ, Esc, Backspace và nút Mặc định, đồng thời xuất ảnh khi đặt KEYRA_PREVIEW_DIR. Thử thủ công: đổi từng dòng rồi dùng phím mới trong ứng dụng khác, đổi phím mở tìm kiếm sang tổ hợp đang bị chiếm, giữ Win khi ghi phím và kiểm tra Start không mở, khởi động lại Keyra để xác nhận phím đã lưu.
