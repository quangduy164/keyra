# Keyra

Launcher Windows điều khiển bằng bàn phím. Bản đầu dùng menu Win32 để kiểm tra luồng phím tắt trước khi tích hợp GPUI.

## Chạy trên Windows x64

Cần Rust stable (edition 2024, MSVC), Visual Studio Build Tools với Desktop development with C++ và Windows SDK.

```powershell
cargo run --locked
```

App chờ ở nền. Nhấn **Alt+Space** hoặc bấm biểu tượng K trên khay hệ thống để mở menu. Chọn bằng số hoặc phím mũi tên và Enter. **Esc** chỉ đóng menu. Nhấn **Q** trong menu để thoát hẳn Keyra (hoặc **4** với cấu hình mặc định).

### Hyper Key

Nhấn **Alt+Space**, thả ra rồi nhấn **H** để bật/tắt. Biểu tượng K chuyển từ xám sang tím khi bật. Thay đổi trong menu chỉ áp dụng cho phiên hiện tại. Đặt `hyper = true` trong cấu hình riêng nếu muốn bật từ lúc khởi động.

| Thao tác khi bật Hyper | Kết quả |
| --- | --- |
| Giữ Caps Lock + ↑ / ↓ | Cuộn lên / xuống |
| Giữ Caps Lock + F | Chọn theo nhãn |
| Giữ Caps Lock + W / A / S / D | Lên / trái / xuống / phải, có lặp |
| Giữ Caps Lock một mình rồi thả | Không gửi phím |
| Ctrl+Alt+Backspace | Tắt Hyper, trả Caps Lock về bình thường |

Nếu Caps Lock đang bật chữ hoa, tắt chữ hoa trước khi bật Hyper. Tổ hợp khác vẫn chuyển phím đi và hủy Esc. Windows có thể chặn điều hướng vào ứng dụng có quyền cao hơn Keyra.

Alt+Space thay thế menu hệ thống mặc định khi Keyra đang chạy và có thể xung đột với launcher khác. Nếu đăng ký thất bại, đóng phiên Keyra cũ hoặc dùng cấu hình riêng:

```powershell
Copy-Item config/default.toml keyra.toml
notepad keyra.toml
cargo run --locked -- keyra.toml
```

Đổi shortcut thành "Ctrl+Alt+Space". Thứ tự commands là thứ tự menu. Có thể bỏ lệnh, không thêm đường dẫn tùy ý. Quit luôn được thêm cuối. Không truyền đường dẫn thì dùng cấu hình mặc định nhúng lúc build.

### Bảng phím tắt và cuộn trang

Giữ riêng **Caps Lock** khoảng 600 ms để xem bảng phím tắt. Tiếp tục giữ Caps và nhấn W/A/S/D (mũi tên), ↑/↓ (cuộn) hoặc F (hiện nhãn) để thực hiện ngay. Thả Caps để đóng bảng. Sau khi chọn nhãn tím, nếu vẫn giữ Caps, bạn có thể nhấn ↑/↓ ngay để cuộn vùng vừa ghim.

**Smart Scroll:** Caps + ↑ cuộn lên, Caps + ↓ cuộn xuống. Nhấn nhanh gửi một nấc cuộn. Sau 220 ms, tốc độ cuộn tăng dần từ 7 lên 24 nấc/giây trong 1,8 giây. Thả phím để ngừng gửi lệnh cuộn. Khoảng cách thực tế tùy ứng dụng. Keyra không di chuyển chuột. Chạm riêng Caps Lock không gửi Esc.

Nếu ứng dụng không khai báo vùng cuộn cho danh sách bên cạnh (ví dụ danh sách chat), Keyra thử nhận diện khung chứa danh sách dài vượt cửa sổ và đặt nhãn tím ở góc trên bên trái của khung.

Keyra ưu tiên vùng đã ghim, sau đó là vùng có focus bàn phím, rồi vùng nội dung chính. Nếu không thấy vùng cuộn, Keyra thử gửi lệnh đến điều khiển đang có focus hoặc giữa cửa sổ hiện tại. Một số ứng dụng tự vẽ giao diện có thể không nhận lệnh này.

Muốn cuộn vùng khác, nhấn **Caps + F** rồi gõ **nhãn tím ↕** trên vùng cần cuộn. Vùng đã ghim có dấu **✓** khi mở lại bảng nhãn. Chọn lại để bỏ ghim hoặc chọn vùng khác để đổi. Ghim được lưu riêng cho từng cửa sổ trong phiên Keyra, không theo tab. Nếu bố cục thay đổi, có thể cần chọn lại.

Đặt `extended_shortcuts = true` trong cấu hình riêng nếu muốn dùng lại Caps + M (chuột), R/T (đầu/cuối), Z/X (lùi/tiến), Shift + ↑/↓ (cuộn nhanh) và chạm Caps để gửi Esc.

### Mouse Mode

Khi Hyper bật, mở menu bằng **Alt+Space** và nhấn **M**. Thanh hướng dẫn hiện cuối màn hình. Trong chế độ này dùng các phím sau **không cần giữ Caps Lock**:

| Phím | Thao tác |
| --- | --- |
| W / A / S / D | Lên / trái / xuống / phải; giữ hai hướng để đi chéo |
| Shift / Ctrl | Tăng tốc / chính xác từng pixel |
| Q / E | Click trái / phải |
| Space | Giữ để kéo bằng WASD, thả để đặt xuống |
| Esc | Nhả chuột nếu đang kéo và về chế độ bàn phím |

### Hint Mode

Giữ Caps đến khi bảng hướng dẫn hiện để Keyra chuẩn bị nhãn trước. Bạn cũng có thể bấm Caps + F ngay. Nếu đóng bằng Esc rồi mở lại trong 1,5 giây, Keyra có thể dùng lại nhãn khi cửa sổ và bố cục vẫn giữ nguyên.

Bật Hyper bằng **Alt+Space → H** nếu biểu tượng K đang xám. Trong cửa sổ cần thao tác, nhấn **Caps + F** rồi thả cả hai phím. Cũng có thể chọn **F** từ menu Keyra.

- Gõ chữ trên nhãn vàng để click nút, liên kết hoặc đặt focus vào ô nhập. Không cần Enter.
- Nhãn tím chỉ đổi vùng cuộn. Bạn vẫn gõ được ở ô nhập cũ.
- Với nhãn hai chữ, sau phím đầu chỉ còn các chữ tiếp theo có thể chọn. **Backspace** hiện lại mọi nhãn, **Esc** hủy.
- Keyra đọc tối đa 400 mục qua Windows UI Automation trên màn hình chứa cửa sổ đang dùng. Khi đổi cửa sổ hoặc di chuyển cửa sổ, mở lại Hint Mode. Nếu thiếu nhãn, nhấn Esc rồi chọn Mouse trong menu.

## Kiểm tra và đóng gói

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked
```

Chạy target/release/keyra.exe để dùng không có console. Xem [kiến trúc](docs/architecture.md).
