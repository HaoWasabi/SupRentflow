export type ServiceBillingKind = "CO_DINH" | "SO_LUONG" | "CHI_SO";

export interface DichVuResponse {
    maDichVu: number;
    tenDichVu: string;
    donViTinh: string;
    donGia: number;
    kieuTinh: ServiceBillingKind;
    trangThai: "hoatDong" | "daNgung";
    maQuanLy: number;
}

export interface DichVuRequest {
    tenDichVu: string;
    donViTinh: string;
    donGia: number;
    kieuTinh: ServiceBillingKind;
    trangThai?: "hoatDong" | "daNgung";
}

export interface ContractServiceRequest {
    maDichVu: number;
    donGiaThoaThuan?: number;
    soLuongMacDinh?: number;
}

export interface ContractService extends ContractServiceRequest {
    tenDichVu: string;
    donViTinh: string;
    kieuTinh: ServiceBillingKind;
    trangThai: string;
    trangThaiDichVu: string;
}

export interface UsageDetailRequest {
    maDichVu: number;
    soLuong?: number;
    chiSoCu?: number;
    chiSoMoi?: number;
    heSo?: number;
}
