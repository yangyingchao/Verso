**PPW5 Physical QA — owner layout corrections, chờ review**

Follow-up hẹp trên baseline `debf899057eadd48892b6f47f486f9a4bd861ac9`. Các sửa chức năng của Physical QA được giữ. Phạm vi gồm cả mục đơn giản hóa popup Home Progress trong yêu cầu của owner.

| Yêu cầu | Kết quả |
| --- | --- |
| Folder browser | Thư mục gốc trong fixture giống feedback có 7 hàng Portrait, 4 hàng Landscape. Vùng đường dẫn tĩnh giảm từ 38 xuống 24 px thiết kế để đủ thêm hàng, rồi mới chia đều phần dư cho chiều cao hàng. Target vẫn tối thiểu 44 px. Danh sách ngắn không được kéo giãn thành một vài hàng khổng lồ và không tạo hàng giả. Up, footer, Add, note bảo vệ, overlap admission và pagination giữ nguyên. Khi có thêm hàng Up hoặc thông báo bảo vệ, capacity được tính theo diện tích còn lại thực tế. |
| Turning Pages Portrait | Nhóm selector/toggle được hạ đến sát allocation Back/Next. Sơ đồ tăng từ 156 × 208 lên 188.25 × 251 px thiết kế, giữ tỷ lệ 3:4 và mapping. Selector ngang nằm dưới hình, Bookmark corner nằm dưới selector. Navigation không di chuyển, hit targets không chồng lấn. Phản hồi chạm thử có sẵn được giữ ở khoảng giữa Back/Next để hình có thể lớn lên mà không bỏ hành vi cũ hoặc thêm copy mới. |
| Turning Pages Landscape | Sơ đồ 272 × 204 px nằm bên trái, tăng từ 224 × 168. Bên phải là Standard, Left-handed, Halves trong ba hàng dọc, mỗi hàng 44 px. Bookmark corner cùng cột, dưới ba lựa chọn. Vẽ và input dùng cùng geometry của Segmented. |
| Settings Library & Home | Bỏ Control::Progress, row, handler, popup và entry search tương ứng. Kiểm tra mọi trang Settings ở cả hai orientation đều không còn Home progress. Hai giá trị lưu, default và phép tính vẫn giữ trong Store và Home. Search/restore của control Home còn lại được kiểm tra qua owner thực tế. |
| Homepage popup | Bỏ Display/Scope và khoảng dành cho heading. Giữ ba lựa chọn mode, một đường chia ngang rồi Chapter/Book với một đường chia dọc. Một viền ngoài đen 1.5 px thiết kế dùng chung chuẩn Library. Segmented trong popup không vẽ khung ngoài riêng. Những caller Segmented khác tiếp tục dùng cách vẽ cũ. Selected fill đen/chữ trắng, anchor, fitting, immediate close, chọn lại Scope hiện tại, outside dismissal và lưu độc lập được giữ. |

42 kiểm thử native tập trung duy nhất đã đạt, bao gồm ba kiểm thử mới về bố cục, topology viền và lưu/đóng popup qua owner Home. Các nhóm được chạy gồm FolderPicker, Setup, Settings Library & Home, Settings Search, PopupMenu và Segmented. Không chạy workspace suite.

- [Kiểm thử](evidence/focused-tests.log)
- [Clippy nghiêm ngặt cho tất cả target host của verso](evidence/clippy.log)
- [Desktop build](evidence/build.log)
- [Formatting](evidence/format.log)
- [Lệnh kiểm tra](evidence/commands.txt)
- [Danh sách đường dẫn thay đổi](evidence/changed-paths.txt)
- [Định danh nguồn và bảo toàn invariant](evidence/source-identity.json)

Có 11 ảnh native sau sửa ở 1236 × 1648 và 1648 × 1236, gồm mọi trang Settings liên quan, Folder browser, Turning Pages và popup Homepage. Thư mục ngắn và thao tác mở sách dùng fixture độc lập. Ảnh Folder/Turning/Home popup trước sửa được tái sử dụng từ evidence baseline. Các ảnh Settings trước sửa được chụp bằng desktop binary có sẵn trước khi build thay đổi này.

Ảnh native kích thước đầy đủ đã được xem trực tiếp, gồm sơ đồ hai hướng, bốn hàng folder Landscape, popup và cả phần Settings không còn row cũ. Hai tờ đối chiếu chỉ sắp xếp ảnh native.

- [Đối chiếu layout](layout.jpg)
- [Đối chiếu popup](progress.jpg)
- [Ảnh đầy đủ sau sửa](evidence/after)
- [Trạng thái của 11 frame](evidence/after/receipts.json)

Không đổi BookState, lưu settings, D7/I5.2, quyền nguồn/Web Books, launcher, rotation hoặc các sửa chức năng đã được giữ lại. 166 canonical IDs, 292 feedback records và NETWORK_UPDATES=false được đối chiếu bảo toàn. Các tệp có sẵn của owner được giữ nguyên. Không truy cập hoặc thay đổi dữ liệu Kindle trong đợt này.

Chưa có xác minh e-ink/touch trên PPW5 cho follow-up này. Không build ARM, tạo ZIP, cài Kindle, push hoặc release. Dừng tại owner review.
