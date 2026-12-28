# Đo trên Ubuntu

Trước khi đo, chạy [bài GTK và AT-SPI](../linux/README.md). Lần kiểm tra sau khi tách module: 5/5 test qua trên Ubuntu 22.04 WSL, Xvfb 1024×768, Cairo, GLX tắt. Đây là kiểm thử chức năng, chưa đo độ trễ GNOME 46.

## Đo trực tiếp trên GNOME 46 Wayland

- Dùng cùng gói release, ứng dụng đích, nội dung, tỷ lệ hiển thị và nguồn điện cho mỗi lượt của một bản. Ghi số nhãn và phiên bản ứng dụng.
- Quay ở tốc độ khung hình đã biết. Đếm từ lúc bấm F khi giữ Caps đến khung hình đầu có nhãn. Ghi riêng lần giữ ngắn và lần giữ đủ để quét trước. Với launcher, tính từ Super + Space đến lúc ô tìm kiếm có tiêu điểm.
- Tách lượt đầu sau khi worker đã thoát khỏi lượt lặp khi worker còn chạy. Lấy ít nhất 30 mẫu mỗi nhóm. Quy đổi `ms = số khung × 1000 / fps`, báo trung vị, P95 và số lần lỗi. Không so trực tiếp với số đo chỉ tính thời gian quét Windows.
