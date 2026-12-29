# Kiến trúc Keyra

Hai bộ tích hợp hệ điều hành dùng chung thư viện Rust:

```text
keyra (crates/keyra-app) ────► keyra-windows
       │                            │
       └─────────► keyra-core ◄─────┘
                       ▲
GTK4 (gtk-rs) ─── keyra-linux ──► core.js (lúc đóng gói GNOME)
```

- **keyra-app**: điểm khởi động, đọc TOML bằng Serde, kiểm tra phím tắt, báo lỗi cấu hình trước khi đăng ký với hệ điều hành.
- **keyra-core**: lệnh, phím tắt đổi được (`keys.rs`: tên phím, mặc định, kiểm tra trùng), nhãn, xếp hạng, bí danh, lịch sử, ngưỡng kéo và tốc độ cuộn. Không gọi Win32, đọc file hoặc tạo tiến trình. Có thể kiểm thử độc lập.
- **keyra-windows**: sở hữu cửa sổ ẩn, menu và hotkey trên cùng một thread. Giới hạn unsafe ở biên Win32. Dùng windows-sys thuộc dự án windows-rs.

- **keyra-linux**: một tệp thực thi Rust cho CLI, launcher GTK4 (gtk-rs) và tiến trình quét AT-SPI. Launcher gọi trực tiếp keyra-core. GNOME Shell giữ phím, con trỏ và kích hoạt cửa sổ; worker AT-SPI kiểm tra điểm trước khi vẽ nhãn và trước khi nhấp. Cấu hình riêng dùng GSettings và XKB.

## Vòng đời trên Windows

1. App tạo Menu từ danh sách tên lệnh hợp lệ. Quit luôn ở cuối.
2. Popup đăng ký RegisterHotKey với MOD_NOREPEAT. GetMessageW chờ sự kiện thay vì liên tục kiểm tra bàn phím.
3. WM_HOTKEY bật/tắt cửa sổ launcher.rs. Ô EDIT nhận văn bản qua TranslateMessage. search.rs dùng luồng COM riêng để lấy AppsFolder. Lọc trong RAM theo tên ứng dụng và danh sách tệp do người dùng chọn, lưu riêng trong LocalAppData. Khi nhấn Enter, keyra-app-lookup dò cửa sổ ứng dụng. Với tệp, keyra-status dùng lại danh sách tab đã quét trong 1,5 giây, kiểm tra lại PID, cửa sổ và đường dẫn đầy đủ trước khi chọn tab. Nếu không khớp thì quét lại. Đóng launcher sẽ bỏ bộ nhớ đệm. Ctrl + Enter bỏ qua worker. Đổi truy vấn hoặc đóng bảng hủy kết quả cũ. Biểu tượng K mở TrackPopupMenu.
4. Lệnh được ánh xạ sang chương trình trong Windows. Quit kết thúc vòng lặp; Drop giải phóng menu, hotkey và cửa sổ.

## Mở rộng theo tính năng

- Thêm lệnh: cập nhật Command, nhãn, tên cấu hình và nhánh thực thi Windows; thêm test thứ tự và hủy. Không thực thi chuỗi shell lấy từ TOML.
- Win+Space: hook riêng chuyển tổ hợp này thành Win + một phím còn trống từ F13 đến F24 đã đăng ký để launcher nhận quyền lấy tiêu điểm ngay cả khi Hyper tắt. Alt+Space và Ctrl+Alt+Space đăng ký trực tiếp.
- Hyper Key: `keyra-core/src/hyper.rs` theo dõi việc giữ Caps và nhận diện tổ hợp phím. `keyboard.rs` giữ hook trong vòng đời Keyra để nhận Caps + H, bỏ qua input mô phỏng. Khi Hyper tắt, Windows nhận Caps Lock ngay khi nhấn. Nếu tiếp theo là H, hook gửi nhả và nhấn lại Caps để khôi phục trạng thái chữ hoa. Chỉ bật Hyper nếu đăng ký được Ctrl + Alt + Backspace. Khi đổi trạng thái, tiếp tục chặn phím lặp cho đến khi thả Caps và H.
- Launcher: cập nhật danh mục không hủy truy vấn tìm cửa sổ tài liệu. HistoryWriter ghi tuần tự bản mới nhất của usage.tsv và hoàn tất lần ghi cuối khi thoát. Bí danh cục bộ ghi đè theo từ khóa khi tải danh mục.
- Khay hệ thống: `tray.rs` nhận callback Shell và TaskbarCreated trên cửa sổ ẩn, chuyển yêu cầu về vòng lặp chính. Khi thoát, session giải phóng icon và hook trước khi hủy cửa sổ.
- Khi giữ Caps, F mở nhãn, ↑/↓ cuộn, H bật/tắt Hyper. Các phím chữ khác đi thẳng tới ứng dụng.
- Hint: một worker COM MTA xử lý cả quét trước khi bảng hướng dẫn hiện và Caps + F. Worker giữ tối đa một bộ nhãn để dùng lại trong 1,5 giây theo HWND, PID, kích thước, vị trí, màn hình và phiên bản giao diện. Phím điều hướng, cuộn và sự kiện Windows về đổi cửa sổ hoặc bố cục làm mất hiệu lực bộ nhãn. Từng phiên có channel riêng và thông báo READY. Timer 100 ms dùng cho trạng thái chờ, kiểm tra cửa sổ và dự phòng. Khi quét, worker loại các điểm bị cửa sổ khác che và dùng vai trò ARIA cùng quan hệ cha con để giữ nút của lớp thông báo trước khi loại điểm trùng. Khi chọn nhãn vàng, worker di chuyển chuột, chờ giao diện phản hồi rồi kiểm tra cửa sổ và mục dưới con trỏ trước khi nhấp trái một lần. Mỗi cạnh được phép lệch tối đa 2 pixel nếu điểm đích vẫn nằm trong mục. Với điều khiển có HWND riêng, kiểm tra trực tiếp HWND và kích thước; với mục ảo, kiểm tra quan hệ trong cây UI Automation. Không đọc nội dung ô nhập.
- Cuộn trang: pacing.rs bật bộ hẹn giờ độ phân giải cao khi đang cuộn (16 ms) hoặc theo dõi kéo chọn chữ (8 ms trong 160 ms đầu, 20 ms khi chờ lâu, 32 ms khi Windows đang kéo). Vòng lặp chờ đồng thời timer và thông điệp Windows; khi nghỉ quay lại GetMessageW. Tốc độ dựa trên thời gian thực, giới hạn phần bù khi máy bận và giữ phần lẻ giữa các bước.
- Smart Scroll: scroll.rs lưu vùng ghim theo HWND và PID trong RAM. Worker COM MTA nhận delta qua hàng đợi có giới hạn, ưu tiên thanh cuộn Win32 trực tiếp, nếu cần thì tìm ScrollPattern qua UI Automation. Chọn theo ghim, focus rồi kích thước và vị trí vùng. Điều khiển native nhận WM_MOUSEWHEEL, vùng ảo dùng ScrollPattern. Khi đổi cửa sổ, không chuyển phần còn lại của lượt cuộn sang cửa sổ mới.
## Tìm code theo lỗi

Đường dẫn tương đối với `crates/<crate>/src/`. Tệp cùng tên với thư mục là đầu vào của module.

| Hiện tượng | Bắt đầu từ | Theo tiếp |
| --- | --- | --- |
| Sai kết quả trên cả hai hệ | keyra-core/search.rs: chuẩn hóa, lập chỉ mục | search/aliases.rs, ranking.rs (Nucleo), history.rs |
| Sai hàng hoặc icon Windows | keyra-windows/launcher.rs: cửa sổ, DPI | launcher/model.rs, canvas.rs (Direct2D/DirectWrite), render.rs, picker.rs |
| Enter mở nhầm | launcher/input.rs → actions.rs | search/workers.rs → app_window.rs hoặc documents.rs |
| Không thấy ứng dụng hay mất lịch sử | search/catalog.rs | search/storage.rs |
| Thiếu nhãn / bấm sai | hints.rs → automation.rs | automation/scanner.rs → visibility.rs |
| Đổi phím không có tác dụng (Ubuntu) | keyra-linux/launcher/keys.rs → settings.rs (GSettings, cú pháp accelerator) | linux/gnome/extension.js `_rebind`, keys.js |
| Đổi phím không có tác dụng | keyra-core/keys.rs → keyra-windows/bindings.rs | keyboard.rs (bảng phím và chế độ ghi), launcher/settings.rs, lib.rs (đăng ký lại hotkey) |
| Mất chữ đầu | keyboard.rs → drag.rs | automation/selection.rs cho liên kết và dò terminal |
| Cuộn sai vùng | scroll.rs | scroll/discovery.rs → delivery.rs |
| GTK mở sai mục | keyra-linux/launcher.rs → launcher/actions.rs | catalog.rs và linux/gnome/launcher.js |

Phân biệt kết quả tìm cửa sổ: `Ok(Some(hwnd))` chuyển cửa sổ, `Ok(None)` cho phép mở ứng dụng, `Err` báo lỗi và dừng. Không biến lỗi COM thành lệnh mở mới. Nếu người dùng đổi truy vấn, bỏ phản hồi cũ trước khi xử lý.

## Kiểm tra thủ công trước phát hành

Hook ghi cửa sổ, loại con trỏ và tọa độ ở lần nhấn Caps đầu tiên, trước khi gửi ARM. Windows có thể gọi hook với DPI mặc định của tiến trình. Khi lấy tọa độ, hook tạm dùng Per-Monitor V2 như luồng xử lý kéo rồi khôi phục ngữ cảnh cũ. Nếu trộn hai hệ tọa độ, ở 125% điểm đầu có thể chỉ bằng 80% vị trí thực, khiến thao tác kéo bắt đầu ngay cả khi chưa vuốt. drag.rs dùng điểm đó để tính ngưỡng vuốt. Keyra giữ nguyên điểm nhấn Caps, để ứng dụng tự xác định vị trí chữ như kéo chuột trái. Với ConsoleWindowClass, Keyra chỉ nhận điểm trong vùng nội dung. Khi Windows Terminal không hiện con trỏ chữ I, worker UI Automation kiểm tra TermControl tại điểm bắt đầu; kết quả chỉ có hiệu lực trong lần giữ Caps đó. Khi dịch ít nhất 5 pixel, SendInput gửi tọa độ vật lý đã lưu khi nhấn Caps cùng cờ nhấn trái trong một sự kiện. Sự kiện thứ hai kéo đến vị trí hiện tại trên màn hình ảo. Khi thả Caps hoặc dùng phím khác, DISMISS kết thúc thao tác kéo. Drop nhả nút trái và giữ nguyên vùng chọn. Không cần hook chuột.

Với IDC_HAND trên chữ bấm được, luồng keyra-text tách khỏi quét nhãn, lấy tọa độ mỗi 16 ms khi vuốt. Luồng này dùng TextPattern.RangeFromPoint ở điểm đầu và điểm hiện tại, rồi gọi Select theo thứ tự hai đầu vùng chữ. Nếu hai đầu trùng vị trí chữ, Keyra không tự mở rộng vùng chọn ra toàn liên kết. Không phát sự kiện chuột nếu ứng dụng không hỗ trợ TextPattern. Mỗi lần vuốt có kênh tọa độ riêng; worker bỏ qua các điểm trung gian khi ứng dụng phản hồi chậm.

Các phím cuộn và bảng hướng dẫn đi qua CONTROL_EVENT. controls.rs quản lý timer theo thời gian giữ Caps và cuộn. Kiểm tra thả Caps trước ↑/↓ có dừng cuộn và dùng lại phím mũi tên bình thường không.

Mở từ cửa sổ đang nhập liệu, nhấn Esc và kiểm tra focus. Với cấu hình mặc định `commands = []` kiểm tra menu H/F/Q. Chỉ kiểm tra phím số khi đã cấu hình thêm lệnh. Kiểm tra khi shortcut đã bị chiếm, khi đổi file cấu hình và khi mở lại sau Quit. Kiểm tra DPI 100% và 150% trên máy nhiều màn hình.

## Kết thúc thao tác và thời gian nghỉ trên Windows

- Mỗi lần nhấn Caps có mã riêng đi kèm ARM. Hook lưu cả tọa độ thả Caps, còn tổ hợp phím khác hủy lần vuốt. Nếu lượt vuốt kết thúc trước khung đầu, chỉ phát lại khi điểm cuối còn mới (dưới 120 ms), cửa sổ vẫn đúng và chuột chưa đi xa. Terminal cần xác nhận vùng chữ trước khi kéo. Worker chọn liên kết kiểm tra mã phiên trước khi gọi Select; lệnh đã gửi cho ứng dụng không thể thu hồi.
- Khi nhận sự kiện thay đổi bố cục, phiên nhãn từ chối phím cũ, ẩn nhãn ở lần kiểm tra tiếp theo và đợi 80 ms ổn định. Timer 100 ms quyết định lúc quét lại. Kênh chọn của lần trước được đóng trước khi gửi yêu cầu mới. Nếu giao diện thay đổi liên tục, dừng chờ sau 4 giây.
- Sau 15 giây đóng launcher, timer ngắt các kênh tải icon, dò cửa sổ và trạng thái tài liệu, giải phóng danh sách kết quả và xóa cache icon nếu quá 32 mục. Danh mục ứng dụng và lịch sử vẫn sẵn sàng. Timer Caps kiểm tra lúc nghỉ, ngắt hook theo dõi bố cục, worker quét, chọn chữ và cuộn, giữ ghim còn hợp lệ. Không đóng luồng đang xử lý nhãn hoặc kéo.
