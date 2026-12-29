# Thay đổi của Keyra

## Chưa phát hành

- Ubuntu: thêm màn **Phím tắt** (lưu trong GSettings, tiện ích tự gán lại phím), tìm theo chữ đang soạn của bộ gõ, canh giữa cửa sổ tìm kiếm. `keyra info` in tùy chọn bàn phím và nêu tùy chọn Caps gây xung đột; thêm `keyra caps-clear`.

- Windows: thêm màn **Phím tắt** trong launcher để đổi phím mở tìm kiếm và bốn phím sau Caps. Phím được lưu trong `keys.txt`; bảng hướng dẫn, menu khay và thông báo hiển thị theo phím đang dùng. Xem [hướng dẫn](docs/windows.md).

- Windows: giữ Caps + vuốt ngoài vùng chữ hoạt động như giữ chuột trái (ô Excel, tệp, thanh trượt), bắt đầu sau 12 pixel. Vùng chữ, liên kết và Terminal giữ nguyên.

- Windows: thêm [bài đo RAM 500 lượt](docs/benchmark-windows.md) qua `scripts/benchmark.ps1 -SkipIdle -Memory`.

- Windows: dùng Direct2D và DirectWrite cho tìm kiếm và quản lý tệp. Icon trong suốt, nút Gỡ theo dòng và phím tắt gọn hơn. Xem [quy tắc và ảnh mẫu](design.md).

- Windows và Ubuntu Preview 8: Caps + F giữ nhãn khi quét nền, cập nhật vị trí theo định danh UI Automation hoặc AT-SPI. Hủy mã đang gõ nếu nhóm mục tương ứng thay đổi.

- Ubuntu Preview 7: cải thiện vuốt nhanh, terminal và liên kết, nhận mã nhãn sớm, kiểm tra lại bố cục và tự dò vùng cuộn. Launcher GTK hỗ trợ phân trang, tìm tab theo đường dẫn và mở lại nhanh. Thêm Ctrl + Alt + Esc để khôi phục Caps Lock và [số đo GTK](docs/benchmark-linux.md).

- Windows: lưu điểm thả Caps cho cú vuốt nhanh, hủy chọn chữ cũ khi bắt đầu lần mới, tự làm mới nhãn khi bố cục đổi.
- Khởi tạo luồng launcher theo nhu cầu và giải phóng khi nghỉ. Thêm [bộ đo Windows](docs/benchmark-windows.md).

- Windows: sửa lỗi Caps + vuốt bắt đầu lệch lên trên và sang trái khi Windows phóng to màn hình. Không tự chọn cả liên kết nếu không xác định được phần chữ.
- Windows: phân biệt lỗi quét, hàng đợi đầy, quá thời gian và kết quả không có nhãn. Khi không khởi tạo được COM, Enter báo lỗi thay vì đợi hết hạn hoặc tự mở thêm cửa sổ.
- Thêm [log tùy chọn trên Windows](docs/debugging.md). Không cần đổi cấu hình hoặc phím tắt.
- Tách xếp hạng và lịch sử trong Rust Core; chia nhỏ launcher Windows và GTK4, UI Automation, tìm kiếm và cuộn. Bổ sung kiểm tra tự động trên Windows và Ubuntu.
