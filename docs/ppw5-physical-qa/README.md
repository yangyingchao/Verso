**PPW5 Physical QA Corrections — chờ owner review**

Đợt sửa này xử lý chín phản hồi trong IMG_2633–IMG_2641 và yêu cầu bổ sung về viền popup. Tệp hiện có là `/Users/thienel/Downloads/Archive.zip`, chứa đúng chín ảnh HEIC được nêu. Các ảnh gốc đã được xem, không đưa ảnh cá nhân vào commit.

Mốc nguồn trước sửa là `7fc8da110f751906a66ba5b084b9fdd56c928565`. Lần cài Kindle được xác minh gần nhất có ứng dụng ARM từ `12c0d4d66871a5eec0398957ceeceb1224acc32f`, SHA-256 `539ac12acafb1f464e1701d3bbff09e4a69ae8075dfb96b934dd71261f74caa2`, và launcher `7fc8da11`. Kindle không được kết nối trong đợt QA này. Bằng chứng mới là kiểm thử và ảnh native trên host, dùng dữ liệu thử độc lập.

| Mục | Nguyên nhân và cách xử lý |
| --- | --- |
| 1. Add Library folder | Đoạn cảnh báo overlap chiếm một vùng ghi chú riêng và làm mất một hàng đầy đủ. Ẩn riêng đoạn này, tiếp tục từ chối thêm parent có watched children. Đưa pager về vị trí footer cố định thay vì đặt sát hàng cuối. Danh sách dài hiển thị 6 hàng Portrait thay cho 5, Landscape giữ 3 hàng với target 44 px. Danh sách ngắn, Up, trạng thái Add và bảo vệ overlap/identity vẫn hoạt động. |
| 2. Turning pages | Nhóm cũ có sơ đồ nhỏ và được cân giữa bằng chiều cao cố định. Sơ đồ mới dùng 156 × 208 px Portrait và 224 × 168 px Landscape theo hệ tọa độ thiết kế. Các lựa chọn và Bookmark corner được đặt thấp hơn, giữ nhóm gần nhau. Back/Next giữ vị trí cũ. Hàm vẽ và ánh xạ tap zone giữ nguyên. |
| 3. Open Library | Gesture ở Library đặt `open_library.enabled=false` cho nút đang ẩn. Khi quay về Home, nhánh draw không đồng bộ lại giá trị đó. Đây là trạng thái disabled giữ lại được tái hiện trên host. Nhánh Home first-use hiện đồng bộ enabled trước khi vẽ, theo cùng cách các nút first-use khác đang dùng. Mẫu pixel bên trong nút đổi từ 255 trước sửa sang 0 sau sửa trong cả hai hướng. Nút tiếp tục mở Library. Chưa khẳng định về ghosting vật lý sau cập nhật. |
| 4. Neo dropdown | Settings truyền cả body làm anchor. Home tự dịch anchor theo chiều cao menu ước tính. Cả hai hiện truyền đúng bounds của control. Popup dùng vị trí dưới, trên hoặc bên cạnh theo chỗ còn lại và giới hạn footer. Home Landscape có thể thu chiều rộng trong giới hạn đọc được để đặt bên trái trigger, giữ hàng kích hoạt nhìn thấy. Các menu dạng sheet giữ cách bố trí riêng. |
| 5. File Transfer | Toolbar tạo thêm TransferPrompt trước luồng Transfer đã có. Bỏ prompt và mã chỉ phục vụ prompt đó. Nút trả trực tiếp `Action::OpenTransfer`, dùng lại App owner, admission trước chuyển màn, Session và Wi-Fi Keeper hiện có. Luồng first-use Transfer cũng dùng chung owner này. Chính sách mạng, phiên đang chạy và báo lỗi từ Transfer giữ nguyên. |
| 6. Toolbar Home/Library | Hai màn dùng cùng bố cục nhưng Home chọn glyph và handler Refresh. Cả hai hiện dùng Search, Statistics, Transfer, Quit trong nhóm sát phải. Bốn target 44 × 44 px đã nằm liền nhau, khoảng hở giữa target bằng 0. Không thu nhỏ hoặc chồng target để giảm thêm khoảng cách. Pagination và dock giữ nguyên. |
| 7. Quit | Main loop đã present trước `on_quit`, nhưng yêu cầu thoát không tạo nội dung phản hồi. Thêm trạng thái “Exiting Verso…” và yêu cầu redraw, kể cả với canvas được giữ lại. Chặn gesture lặp trong lúc thoát. Giữ nguyên `check_quit`, lưu, SSH shutdown và recovery. Khi bị từ chối, xóa trạng thái thoát, khôi phục input và hiện lỗi đúng. Không thêm timer hoặc bước xác nhận. |
| 8. Calendar | Legend và mỗi ô chưa có dữ liệu đều thêm “Unknown”/dấu gạch, tạo nhiễu. Bỏ phần này, giữ màu của các ngày có bản ghi, giá trị chưa biết trong tổng kết và “History incomplete · totals may be low”. Không thay aggregation, journal hoặc biến dữ liệu thiếu thành 0. |
| 9. Home Progress | Dữ liệu thực tế đã có hai giá trị độc lập `home_progress_mode` và `home_chapter_scope`, không phải enum năm giá trị. Dùng chung popup có nhóm Display với ba mode và nhóm Scope với Chapter/Book. Hai host chọn và lưu riêng từng giá trị, giữ default Page position/Book và phép clamp cũ. Các giá trị book/chapter đang được Home tính riêng từ reading context. Chọn lại Scope hiện tại cũng đóng ngay. Không đổi schema hoặc tạo tổ hợp tính toán mới. |
| Viền popup bổ sung | `PopupMenu` reference, legacy và Library overflow vẽ viền qua cùng `DrawCx::popup_border`, lấy nét 1.5 px thiết kế từ Library làm chuẩn. Nét màu 0, nền trắng. Vẽ viền sau nội dung để selection không đè lên cạnh. Canvas đặt stroke trong bounds. Bao gồm dropdown Settings, Home/Library và popup Import/Export trong Notes của Reader. Các sheet docked, trang Settings, trigger và hàng thường giữ nguyên. |

61 kiểm thử native tập trung đã đạt, có sáu kiểm thử mới về regression. Các nhóm liên quan gồm popup, folder browser, Home/Library, Exit/USB, Settings Library & Home, Page Layout, Onboarding và Statistics. Sáu ca mới đã được chạy lại sau khi bổ sung việc đóng popup khi chọn lại Scope hiện tại. Không chạy workspace suite. Lỗi của một fixture cũ qua alias thư mục tạm macOS được xử lý bằng cách chạy với `TMPDIR=/private/tmp`, không đổi production admission.

Clippy nghiêm ngặt cho `verso --all-targets`, desktop build, formatting và kiểm tra diff đã đạt. [Log kiểm thử](evidence/regression-tests.log), [Onboarding](evidence/setup-tests.log), [các ca regression mới](evidence/physical-tests.log), [Clippy](evidence/clippy.log), [build](evidence/build.log) và [kiểm tra ảnh native](evidence/native-checks.log) được lưu cùng báo cáo. Số ca giữa các log có chồng lặp.

Ảnh full-resolution giữ trong [before](evidence/before) và [after](evidence/after), dùng viewport 1236 × 1648 và 1648 × 1236. Ảnh nhóm Display/Scope, sơ đồ và các popup đã được xem trực tiếp. Ba tờ đối chiếu chỉ sắp xếp ảnh native, không sửa nội dung ảnh.

- [Layout và điều hướng](layout.jpg)
- [Popup, neo và viền](popups.jpg)
- [Quit và Calendar](feedback.jpg)
- [Mẫu pixel nút Home](evidence/home-primary.json)
- [Danh sách đầy đủ các đường dẫn thay đổi](evidence/changed-paths.txt)
- [Định danh nguồn và binary host](evidence/source-identity.json)
- [Lệnh kiểm tra](evidence/commands.txt)

Các thành phần mã thay đổi nằm ở `app.rs` và test Exit, các owner Home/Library và test B4 tương ứng, `folders.rs`, `settings/library_management.rs`, `setup.rs`, `stats/calendar.rs`, `ui/widget.rs` và `ui/widgets/popup_menu.rs`. `reader_menu.rs` chỉ thêm bounds của tool vào capture desktop để replay native gesture theo control thực tế. Ba script QA tạo journeys, kiểm tra ảnh và sắp xếp đối chiếu.

[Receipt bảo toàn](evidence/preservation.json) xác nhận 166 canonical IDs duy nhất và 292 feedback records, đối chiếu hash với baseline. Không thay BookState, Store, quyền nguồn Library/Web Books, tính toán Reader, rotation, `NETWORK_UPDATES=false` hoặc launcher/install machinery. Các chỉnh sửa và tệp riêng có sẵn của owner được giữ nguyên.

Cần kiểm tra lại trên PPW5 sau khi owner chấp nhận host correction và yêu cầu bản ARM mới. Ưu tiên độ đậm của nút Home qua nhiều lần điều hướng/refresh, viền popup trên e-ink và trong Dark mode, touch cạnh màn hình, phản hồi Quit trước cleanup thực tế, lỗi mạng/Wi-Fi khi mở Transfer trực tiếp và Calendar với lịch sử thật. Những kiểm tra này chưa được thực hiện trên máy trong đợt này.

Không build ARM, tạo ZIP hay cài Kindle. Dừng tại checkpoint owner review.
