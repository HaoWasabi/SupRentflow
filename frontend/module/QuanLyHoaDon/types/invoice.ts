export interface Invoice {
    maHoaDon: number,
    maHopDongPhong: number,
    chiTietHoaDons?: InvoiceDetails[],
    tienPhong: number,
    tienDichVu: number,
    tongTien: number,
    tienConNo: number,
    ngayTao: string,
    capNhatLanCuoi: string,
    thang: number,
    nam: number,
    noiDung: string,
    trangThai: string,
    // Optional extended properties
    tenKhachThue?: string,
    tenPhong?: string,
}

export interface InvoiceDetails {
    id: number,
    maHoaDon?: number,
    maDichVu?: number | null,
    tenDichVu: string,
    donViTinh?: string | null,
    donGia: number,
    thanhTien: number,
    soLuong: number,
    heSo: number,
    tienThucTe: number,
}