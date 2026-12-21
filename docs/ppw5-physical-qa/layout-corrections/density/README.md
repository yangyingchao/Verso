**Library & Home — final page density refinement, chờ owner review**

Baseline 304142af791b17bbdff882cc85f3dd687ff8480c. Chỉ đổi layout LibraryManagement và các script/evidence trực tiếp liên quan.

| Case | Số trang trước → sau | Hàng mỗi trang trước → sau |
| --- | --- | --- |
| 1 folder / Portrait | 1 → 1 | 9 → 9, ảnh giống từng pixel |
| 1 folder / Landscape | 2 → 2 | 5/4 → 6/3 |
| 8 folders / Portrait | 2 → 2 | 8/8 → 8/8, tăng đều chiều cao |
| 8 folders / Landscape | 3 → 3 | 6/5/5 → 6/6/4 |

Trang một trang giữ nguyên geometry đã được chấp nhận. Với nhiều trang, bỏ khoảng trống 8 px thiết kế giữa header và list. Packing dùng target tối thiểu 44 px và group gap tối thiểu 4 px, theo thứ tự controls thực tế. Sau đó mỗi trang tự phân bổ lại chiều cao theo số hàng và số điểm chuyển nhóm của trang đó, với group gap tối đa 8 px.

Hàng được tăng đều theo phần dư. Chọn giới hạn 64 px thiết kế để trang ngắn không bị kéo thành các hàng quá cao. Phần dư vượt giới hạn này được giữ làm khoảng trắng. Không kéo giãn header/footer. Case 3 không thể thêm hàng thứ chín vì riêng 9 target tối thiểu đã vượt chiều cao list, kể cả khi không có group gap.

Case 4 trang hai nhận thêm một hàng theo cùng quy tắc packing, không phải ngoại lệ theo fixture. Các hàng còn lại tăng đều theo geometry của từng trang. Không thêm hàng giả, không đổi thứ tự, không hardcode page count.

10 kiểm thử Settings owner và Search/restore đạt. Kiểm tra 1, 2, 8, 13 thư mục bao gồm thứ tự/reachability, bounds, target 44–64 px và settings không thay đổi. Clippy nghiêm ngặt, desktop build, formatting và diff check đạt. Native renders dùng cùng bốn fixtures, toàn bộ trang ở 1236 × 1648 / 1648 × 1236. Đã xem ảnh thực tế của trang đầu Landscape và trang cuối có hàng tăng chiều cao.

- [Sheet trước/sau](comparison.jpg)
- [Bounds và số hàng của mọi trang](bounds.json)
- [Ảnh native sau sửa](after)
- [Tests](tests.log), [Clippy](clippy.log), [Build](build.log)
- [Đường dẫn thay đổi](changed-paths.txt)

Case 1 được đối chiếu PNG ở mức pixel và không có khác biệt. Footer của các trang nhiều trang vẫn ở đáy và dùng owner/arrow behavior hiện có. Search focus/restore tiếp tục dùng range thực tế. Không thay persistence, D7/I5.2, host khác, canonical IDs, feedback records hoặc dữ liệu Kindle.

Không build ARM, tạo gói hay cài Kindle. Không push/release. Xác minh vật lý vẫn chưa được thực hiện. Dừng cho owner review.
