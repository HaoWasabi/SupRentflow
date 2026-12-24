// Giá trị cho toilet / để xe / sân phơi
export type SharingOption = "rieng" | "chung" | "khong";
// Giá trị cho khóa cổng
export type GateLockOption = "vanTay" | "theTu" | "chiaKhoa" | "khong";

// Thông tin chi tiết phòng (V3). null = chưa nhập.
export interface RoomDetails {
  viTriTang: number | null;
  soLuongXe: number | null;
  toilet: SharingOption | null;
  deXe: SharingOption | null;
  sanPhoi: SharingOption | null;
  khoaCong: GateLockOption | null;
  gioGiac: string | null;
  nuoiThuCung: boolean | null;
  nhanXeDien: boolean | null;
  chungChu: boolean | null;
  cocGiuCho: number | null;
  henDonVaoNgay: number | null;
  linkGoogleMap: string | null;
  tienIchXungQuanh: string | null;
  ghiChu: string | null;
}

export const EMPTY_ROOM_DETAILS: RoomDetails = {
  viTriTang: null,
  soLuongXe: null,
  toilet: null,
  deXe: null,
  sanPhoi: null,
  khoaCong: null,
  gioGiac: null,
  nuoiThuCung: null,
  nhanXeDien: null,
  chungChu: null,
  cocGiuCho: null,
  henDonVaoNgay: null,
  linkGoogleMap: null,
  tienIchXungQuanh: null,
  ghiChu: null,
};

// Tiện nghi trong danh mục
export interface Amenity {
  maTienNghi: number;
  tenTienNghi: string;
  /** true = tiện nghi mặc định của hệ thống (không xóa được) */
  macDinh: boolean;
  thuTu: number;
}

// Tiện nghi gắn với phòng
export interface RoomAmenity {
  maTienNghi: number;
  tenTienNghi: string;
}

// Ảnh phòng (lưu trên Cloudinary)
export interface RoomImage {
  maHinhAnh: number;
  maPhong: number;
  duongDan: string;
  laAnhDaiDien: boolean;
  thuTu: number;
  ngayTao: string;
}

// Frontend Room interface for compatibility with existing components
export interface Room {
  room_id: number;
  name: string;
  typeOfRoom: string;
  address: string;
  width: number;
  height: number;
  furnitures: string[];
  baseRent: number;
  maxTenants: number;
  roomStatus: string;
  managerId: number;
  managerName: string;
  status: string;
  details: RoomDetails;
  amenities: RoomAmenity[];
  coverImage: string | null;
  imageCount: number;
}

// Backend Room response interface
export interface RoomResponse extends Partial<RoomDetails> {
  maPhong: number;
  hoTenQuanLy: string;
  /** Tên trường thực tế backend Rust trả về */
  tenQuanLy?: string;
  maQuanLy: number;
  tenPhong: string;
  loaiPhong: string;
  diaChi: string;
  chieuDai: number;
  chieuRong: number;
  vatDung: string;
  giaThueCoBan: number;
  soLuongKhachToiDa: number;
  trangThai: string;
  tienNghis?: RoomAmenity[];
  anhDaiDien?: string | null;
  soAnh?: number;
}

const pickDetails = (r: RoomResponse): RoomDetails => ({
  viTriTang: r.viTriTang ?? null,
  soLuongXe: r.soLuongXe ?? null,
  toilet: r.toilet ?? null,
  deXe: r.deXe ?? null,
  sanPhoi: r.sanPhoi ?? null,
  khoaCong: r.khoaCong ?? null,
  gioGiac: r.gioGiac ?? null,
  nuoiThuCung: r.nuoiThuCung ?? null,
  nhanXeDien: r.nhanXeDien ?? null,
  chungChu: r.chungChu ?? null,
  cocGiuCho: r.cocGiuCho == null ? null : Number(r.cocGiuCho),
  henDonVaoNgay: r.henDonVaoNgay ?? null,
  linkGoogleMap: r.linkGoogleMap ?? null,
  tienIchXungQuanh: r.tienIchXungQuanh ?? null,
  ghiChu: r.ghiChu ?? null,
});

// Convert backend response to frontend interface
export const mapRoomResponseToRoom = (roomResponse: RoomResponse): Room => {
  return {
    room_id: roomResponse.maPhong,
    name: roomResponse.tenPhong,
    typeOfRoom: roomResponse.loaiPhong,
    address: roomResponse.diaChi,
    width: roomResponse.chieuDai,
    height: roomResponse.chieuRong,
    furnitures: roomResponse.vatDung ? roomResponse.vatDung.split(', ') : [],
    baseRent: roomResponse.giaThueCoBan,
    maxTenants: roomResponse.soLuongKhachToiDa || 4,
    roomStatus: roomResponse.trangThai, // Use the backend status directly
    managerId: roomResponse.maQuanLy,
    managerName: roomResponse.hoTenQuanLy ?? roomResponse.tenQuanLy ?? "",
    status: roomResponse.trangThai, // Keep the raw status as well
    details: pickDetails(roomResponse),
    amenities: roomResponse.tienNghis ?? [],
    coverImage: roomResponse.anhDaiDien ?? null,
    imageCount: roomResponse.soAnh ?? 0,
  };
};

// Bộ lọc nâng cao (gửi kèm API tìm kiếm phòng)
export interface RoomDetailFilters {
  viTriTang?: number;
  soNguoi?: number;
  soXe?: number;
  toilet?: SharingOption;
  nuoiThuCung?: boolean;
  nhanXeDien?: boolean;
  chungChu?: boolean;
  tienNghi?: number[];
}

export const hasDetailFilters = (f: RoomDetailFilters): boolean =>
  f.viTriTang != null ||
  f.soNguoi != null ||
  f.soXe != null ||
  f.toilet != null ||
  f.nuoiThuCung != null ||
  f.nhanXeDien != null ||
  f.chungChu != null ||
  (f.tienNghi?.length ?? 0) > 0;

// Pagination interfaces
export interface PagedResponse<T> {
  content: T[];
  page: number;
  size: number;
  totalPages: number;
  totalElements: number;
  first: boolean;
  last: boolean;
  hasNext: boolean;
  hasPrevious: boolean;
}

export interface ApiResponse<T> {
  message: string;
  data: T;
}
