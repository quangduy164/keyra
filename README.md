# Keyra

Launcher Windows điều khiển bằng bàn phím, viết bằng Rust và Win32.

## Chạy trên Windows x64

Cần Rust stable (edition 2024, MSVC), Visual Studio Build Tools với Desktop development with C++ và Windows SDK.

```powershell
cargo run --locked
```

Nhấn **Alt+Space** để tìm ứng dụng và tệp, kể cả khi Hyper tắt. Gõ tên, chọn bằng **↑/↓**, nhấn **Enter** để mở. **Esc** hoặc nhấn lại **Alt+Space** để đóng. Keyra không đăng ký Win+Space.

Mặc định chỉ tìm ứng dụng trong AppsFolder của Windows. Có thể gõ tắt, ví dụ `vsc` cho Visual Studio Code. Keyra không truy vấn Windows Search hay quét ổ đĩa.

Ứng dụng và tệp bạn thường mở hoặc chuyển tới bằng Keyra được ưu tiên. Có thể gõ tiếng Việt không dấu, ví dụ `de an` để tìm `Đề án`. Tên khớp hoàn toàn vẫn đứng đầu. Mỗi lượt dùng giảm một nửa trọng số sau 7 ngày. Keyra lưu điểm và thời điểm dùng gần nhất theo mã ứng dụng hoặc đường dẫn tệp tại `%LOCALAPPDATA%\Keyra\usage.tsv`, không lưu từ khóa tìm kiếm. Gỡ tệp cũng xóa điểm của tệp đó.

- Với ứng dụng đã có cửa sổ, Keyra ưu tiên đưa cửa sổ khớp gần phía trước nhất lên và khôi phục nếu đang thu nhỏ. Nếu không tìm được cửa sổ phù hợp, Keyra khởi chạy ứng dụng.
- **Đang mở**: Keyra nhận ra cửa sổ ứng dụng hoặc tài liệu. Với Notepad, Word, Excel, PowerPoint, một số trình đọc PDF và trình soạn thảo, Keyra đối chiếu đường dẫn trên tiêu đề hoặc đường dẫn lúc khởi chạy kèm tên tài liệu hiện tại. Nếu ứng dụng mở tệp trong tab nền hoặc không cung cấp đường dẫn, Keyra dùng ứng dụng mặc định.
- Bấm **+ Thêm tệp** để chọn một hoặc nhiều tệp. Bấm **Tệp của tôi** để xem riêng danh sách tệp và **‹ Tất cả** để quay lại.
- Bấm **Gỡ** cạnh tệp để bỏ đường dẫn khỏi danh sách. Tệp gốc vẫn còn trên máy. Có thể dùng **Tab** / **Shift + Tab** để chọn nút rồi nhấn **Enter**.
- Danh sách đường dẫn được lưu tại `%LOCALAPPDATA%\Keyra\files.txt`. **Mất đường dẫn** nghĩa là không còn tìm thấy tệp ở vị trí đã lưu. Nếu đổi tên hoặc di chuyển tệp, gỡ đường dẫn cũ rồi thêm lại.

Để mở menu Keyra, bấm biểu tượng **K** trên khay hệ thống hoặc dùng **Win+B** và các phím mũi tên để tới K rồi nhấn Enter. Menu mặc định gồm Hyper Key, Hint Mode, Mouse và Thoát Keyra. Nhấn **Q** trong menu để thoát hẳn.

### Hyper Key

Nhấn **Ctrl + Alt + H** ở bất kỳ ứng dụng nào để bật hoặc tắt Hyper. Menu biểu tượng **K** hiển thị trạng thái và phím tắt. Nếu tổ hợp đã bị ứng dụng khác chiếm, mở menu K rồi nhấn **H**. Biểu tượng K chuyển từ xám sang tím khi bật. Thay đổi chỉ áp dụng cho phiên hiện tại. Đặt `hyper = true` trong cấu hình riêng nếu muốn bật từ lúc khởi động.

| Thao tác khi bật Hyper | Kết quả |
| --- | --- |
| Giữ Caps Lock + ↑ / ↓ | Cuộn lên / xuống |
| Giữ Caps Lock + F | Chọn theo nhãn |
| Giữ Caps Lock + V | Bôi đen và sao chép chữ |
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

Đổi shortcut thành "Ctrl+Alt+Space" nếu cần. Mặc định `commands = []`. Muốn thêm lại các mục mở nhanh trong menu khay hệ thống, đặt `commands = ["notepad", "calculator", "explorer"]` trong cấu hình riêng. Không truyền đường dẫn thì dùng cấu hình mặc định nhúng lúc build.

### Bảng phím tắt và cuộn trang

Giữ riêng **Caps Lock** khoảng 600 ms để xem bảng phím tắt. Tiếp tục giữ Caps và nhấn W/A/S/D (mũi tên), ↑/↓ (cuộn) hoặc F (hiện nhãn) để thực hiện ngay. Thả Caps để đóng bảng. Sau khi chọn nhãn tím, nếu vẫn giữ Caps, bạn có thể nhấn ↑/↓ ngay để cuộn vùng vừa ghim.

**Smart Scroll:** Caps + ↑ cuộn lên, Caps + ↓ cuộn xuống. Nhấn nhanh gửi một nấc cuộn. Sau 220 ms, tốc độ cuộn tăng dần từ 7 lên 24 nấc/giây trong 1,8 giây. Thả phím để ngừng gửi lệnh cuộn. Khoảng cách thực tế tùy ứng dụng. Keyra không di chuyển chuột. Chạm riêng Caps Lock không gửi Esc.

Nếu ứng dụng không khai báo vùng cuộn cho danh sách bên cạnh (ví dụ danh sách chat), Keyra thử nhận diện khung chứa danh sách dài vượt cửa sổ và đặt nhãn tím ở góc trên bên trái của khung.

Keyra ưu tiên vùng đã ghim, sau đó là vùng có focus bàn phím, rồi vùng nội dung chính. Nếu không thấy vùng cuộn, Keyra thử gửi lệnh đến điều khiển đang có focus hoặc giữa cửa sổ hiện tại. Một số ứng dụng tự vẽ giao diện có thể không nhận lệnh này.

Muốn cuộn vùng khác, nhấn **Caps + F** rồi gõ **nhãn tím ↕** trên vùng cần cuộn. Vùng đã ghim có dấu **✓** khi mở lại bảng nhãn. Chọn lại để bỏ ghim hoặc chọn vùng khác để đổi. Ghim được lưu riêng cho từng cửa sổ trong phiên Keyra, không theo tab. Nếu bố cục thay đổi, có thể cần chọn lại.

Đặt `extended_shortcuts = true` trong cấu hình riêng nếu muốn dùng lại Caps + M (chuột), R/T (đầu/cuối), Z/X (lùi/tiến), Shift + ↑/↓ (cuộn nhanh) và chạm Caps để gửi Esc.

### Mouse Mode

Khi Hyper bật, mở menu từ biểu tượng **K** và nhấn **M**. Thanh hướng dẫn hiện cuối màn hình. Trong chế độ này dùng các phím sau **không cần giữ Caps Lock**:

| Phím | Thao tác |
| --- | --- |
| W / A / S / D | Lên / trái / xuống / phải; giữ hai hướng để đi chéo |
| Shift / Ctrl | Tăng tốc / chính xác từng pixel |
| Q / E | Click trái / phải |
| Space | Giữ để kéo bằng WASD, thả để đặt xuống |
| Esc | Nhả chuột nếu đang kéo và về chế độ bàn phím |

### Chọn văn bản

Nhấn **Caps + V**, thả cả hai phím rồi gõ nhãn cạnh đoạn chữ. Nhấn **Enter** để sao chép và thoát, sau đó dùng **Ctrl + V** để dán. **Esc** đóng chế độ mà không ghi vào clipboard. Nếu ứng dụng hỗ trợ bôi đen, vùng chọn có thể vẫn còn sau khi thoát.

| Khi đã chọn đoạn | Thao tác |
| --- | --- |
| W / S | Dịch đầu vùng chọn về trước / sau một ký tự |
| A / D | Dịch cuối vùng chọn về trước / sau một ký tự |
| Space rồi gõ nhãn thứ hai | Chọn từ đầu đoạn trước đến cuối đoạn sau trong cùng tài liệu, ví dụ nhiều dòng code |
| L | Chuyển giữa chữ và địa chỉ nếu liên kết cung cấp URL HTTP(S) |
| Backspace | Xóa phím nhãn hoặc quay lại danh sách nhãn |

Xem trước nội dung ở cuối màn hình. Mỗi nhãn là một vùng chữ do ứng dụng cung cấp, có thể là cả ô nhập. Keyra bỏ qua ô mật khẩu mà Windows nhận diện. Ảnh, PDF dạng ảnh và ứng dụng không hỗ trợ Windows UI Automation TextPattern có thể không chọn được chữ. Chế độ này sao chép văn bản thuần.

### Hint Mode

Bạn có thể bấm F ngay. Nếu vừa dùng nhãn trong 30 giây qua, lần giữ Caps kế tiếp sẽ chuẩn bị nhãn sau khoảng 25 ms. Khi giữ Caps đến lúc hiện hướng dẫn, Keyra cũng chuẩn bị nhãn. Nếu đóng bằng Esc rồi mở lại trong 1,5 giây, Keyra có thể dùng lại nhãn khi cửa sổ và bố cục vẫn giữ nguyên. Mã nhãn gõ sớm trong khi quét có thể được thực hiện ngay khi có kết quả, trong tối đa 500 ms. Backspace xóa mã, Esc hủy.

Bật Hyper bằng **Ctrl + Alt + H** nếu biểu tượng K đang xám. Trong cửa sổ cần thao tác, nhấn **Caps + F** rồi thả cả hai phím. Cũng có thể chọn **F** từ menu Keyra.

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
