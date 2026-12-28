# Đo trên Ubuntu

## Preview 7 · quét GTK qua AT-SPI

Trên Ubuntu 22.04 WSL, Xvfb 1024×768, Cairo, GLX tắt, release opt-level=2, LTO tắt: **trung vị 11,22 ms, P95 12,87 ms**, 21 lượt liên tục trên cùng worker sau các phép dò chữ. Cửa sổ GTK 420×240 có nút, ô nhập chữ và ô mật khẩu. Đo từ trước khi ghi yêu cầu đến sau khi giải mã JSON trả về, gồm IPC và AT-SPI. P95 là mẫu thứ 20 sau sắp xếp. Không gồm khởi động tiến trình, vẽ nhãn, nhấp hay độ trễ phím trên GNOME.

Để đo lại, dùng môi trường [kiểm thử GTK](../linux/README.md), đặt `CARGO_PROFILE_RELEASE_OPT_LEVEL=2` và `CARGO_PROFILE_RELEASE_LTO=false`, thay lệnh Cargo bằng `cargo test --release --locked -p keyra-linux --test scan -- --include-ignored --nocapture`. Không dùng kết quả này để suy ra tốc độ trên Chromium hoặc so với Windows.

## Đo trực tiếp trên GNOME 46 Wayland

- Dùng cùng gói release, ứng dụng đích, nội dung, tỷ lệ hiển thị và nguồn điện cho mỗi lượt của một bản. Ghi số nhãn và phiên bản ứng dụng.
- Quay ở tốc độ khung hình đã biết. Đếm từ lúc bấm F khi giữ Caps đến khung hình đầu có nhãn. Ghi riêng lần giữ ngắn và lần giữ đủ để quét trước. Với launcher, tính từ Super + Space đến lúc ô tìm kiếm có tiêu điểm.
- Tách lượt đầu sau khi worker đã thoát khỏi lượt lặp khi worker còn chạy. Lấy ít nhất 30 mẫu mỗi nhóm. Quy đổi `ms = số khung × 1000 / fps`, báo trung vị, P95 và số lần lỗi. Không so trực tiếp với số đo chỉ tính thời gian quét Windows.
