# Kiến trúc Keyra

Một chương trình Windows, một vòng lặp nhận sự kiện. Các mũi tên biểu thị phụ thuộc lúc biên dịch:

```text
keyra (crates/keyra-app) ────► keyra-windows
       │                            │
       └─────────► keyra-core ◄─────┘
```

- **keyra-app**: điểm khởi động, đọc TOML bằng Serde, kiểm tra phím tắt, báo lỗi cấu hình trước khi đăng ký với hệ điều hành.
- **keyra-core**: lệnh, nhãn, thứ tự và quy tắc chọn. Không gọi Win32, đọc file hoặc tạo tiến trình. Có thể kiểm thử độc lập.
- **keyra-windows**: sở hữu cửa sổ ẩn, menu và hotkey trên cùng một thread. Giới hạn unsafe ở biên Win32. Dùng windows-sys thuộc dự án windows-rs.

## Vòng đời

1. App tạo Menu từ danh sách tên lệnh hợp lệ. Quit luôn ở cuối.
2. Popup đăng ký RegisterHotKey với MOD_NOREPEAT. GetMessageW chờ sự kiện thay vì liên tục kiểm tra bàn phím.
3. WM_HOTKEY bật/tắt cửa sổ launcher.rs. Ô EDIT nhận văn bản qua TranslateMessage. search.rs dùng luồng COM riêng để lấy AppsFolder. Lọc trong RAM theo tên ứng dụng và danh sách tệp do người dùng chọn, lưu riêng trong LocalAppData. app_window.rs tìm cửa sổ theo đường dẫn thực thi hoặc AppUserModelID trước khi gọi ShellExecuteW. Biểu tượng K mở TrackPopupMenu.
4. Lệnh được ánh xạ sang chương trình trong Windows. Quit kết thúc vòng lặp; Drop giải phóng menu, hotkey và cửa sổ.

## Mở rộng theo tính năng

- Thêm lệnh: cập nhật Command, nhãn, tên cấu hình và nhánh thực thi Windows; thêm test thứ tự và hủy. Không thực thi chuỗi shell lấy từ TOML.
- Win+Space: hook riêng chuyển tổ hợp này thành Win + một phím còn trống từ F13 đến F24 đã đăng ký để launcher nhận quyền lấy tiêu điểm ngay cả khi Hyper tắt. Alt+Space và Ctrl+Alt+Space đăng ký trực tiếp.
- Hyper Key: `keyra-core/src/hyper.rs` phân loại tap, hold và chord theo thời gian sự kiện. `keyboard.rs` giữ hook trong vòng đời Keyra để nhận Caps + H, bỏ qua input mô phỏng. Khi Hyper tắt, Windows nhận Caps Lock ngay khi nhấn. Nếu tiếp theo là H, hook gửi nhả và nhấn lại Caps để khôi phục trạng thái chữ hoa. Mỗi lần điều hướng gửi đủ cặp down/up. Chỉ bật Hyper nếu đăng ký được Ctrl + Alt + Backspace. Khi đổi trạng thái, tiếp tục chặn phím lặp cho đến khi thả Caps và H.
- Launcher: cập nhật danh mục không hủy truy vấn tìm cửa sổ tài liệu. HistoryWriter ghi tuần tự bản mới nhất của usage.tsv và hoàn tất lần ghi cuối khi thoát. Bí danh cục bộ ghi đè theo từ khóa khi tải danh mục.
- Khay hệ thống: `tray.rs` nhận callback Shell và TaskbarCreated trên cửa sổ ẩn, chuyển yêu cầu về vòng lặp chính. Khi thoát, session giải phóng icon và hook trước khi hủy cửa sổ.
- Bố cục mặc định gán WASD, ↑/↓, F và V. Mouse mở từ menu. Tùy chọn extended_shortcuts khôi phục các phím phụ.
- Caps + V: text.rs tìm các vùng chữ đang hiển thị, loại ô mật khẩu và dùng TextPattern trong luồng COM riêng. Chỉ lấy chữ khi người dùng chọn nhãn, không đưa nội dung vào bộ nhớ đệm của Caps + F. Trước khi ghi CF_UNICODETEXT, kiểm tra lại vùng chọn và cửa sổ phía trước. Esc đóng kênh nhận kết quả.
- Hint: một worker COM MTA xử lý cả quét trước khi bảng hướng dẫn hiện và Caps + F. Worker giữ tối đa một bộ nhãn để dùng lại trong 1,5 giây theo HWND, PID, kích thước, vị trí, màn hình và phiên bản giao diện. Phím điều hướng, cuộn và sự kiện Windows về đổi cửa sổ hoặc bố cục làm mất hiệu lực bộ nhãn. Từng phiên có channel riêng và thông báo READY. Timer 100 ms dùng cho trạng thái chờ, kiểm tra cửa sổ và dự phòng. Khi chọn, worker kiểm tra lại vị trí, trạng thái và cửa sổ dưới điểm đích trước khi đặt focus hoặc click. Không đọc nội dung ô nhập.
- Mouse và scroll: pacing.rs chỉ bật bộ hẹn giờ độ phân giải cao khi đang di chuyển (8 ms) hoặc cuộn (16 ms). Vòng lặp chờ đồng thời timer và thông điệp Windows; khi nghỉ quay lại GetMessageW. Tốc độ dựa trên thời gian thực, giới hạn phần bù khi máy bận và giữ phần lẻ giữa các bước.
- Smart Scroll: scroll.rs lưu vùng ghim theo HWND và PID trong RAM. Worker COM MTA nhận delta qua hàng đợi có giới hạn, ưu tiên thanh cuộn Win32 trực tiếp, nếu cần thì tìm ScrollPattern qua UI Automation. Chọn theo ghim, focus rồi kích thước và vị trí vùng. Điều khiển native nhận WM_MOUSEWHEEL, vùng ảo dùng ScrollPattern. Khi đổi cửa sổ, không chuyển phần còn lại của lượt cuộn sang cửa sổ mới.
- Launcher GPUI: tách đăng ký hotkey và thực thi khỏi Popup, chuyển sự kiện cho UI qua kênh. GPUI sở hữu vòng lặp UI; không chạy hai vòng lặp blocking trên cùng thread. Chỉ đưa Nucleo vào khi có danh sách tìm kiếm.
- Clipboard, SQLite và workflow là các bước sau. Chỉ tách crate khi có logic và ranh giới kiểm thử riêng.

## Kiểm tra thủ công trước phát hành

Các phím cuộn, chuột và bảng hướng dẫn đi qua CONTROL_EVENT. controls.rs quản lý timer theo thời gian giữ Caps, cuộn và di chuyển. Mouse sở hữu thao tác kéo và nhả nút trái trong Drop. Kiểm tra thả Space, Esc, Alt+Tab, mở menu và tắt Hyper giữa lúc kéo. Kiểm tra thả Caps trước ↑/↓ có dừng cuộn và dùng lại phím mũi tên bình thường không.

Mở từ cửa sổ đang nhập liệu, nhấn Esc và kiểm tra focus. Mở lại và chọn từng lệnh bằng số. Kiểm tra khi shortcut đã bị chiếm, khi đổi file cấu hình và khi mở lại sau Quit. Kiểm tra DPI 100% và 150% trên máy nhiều màn hình.
