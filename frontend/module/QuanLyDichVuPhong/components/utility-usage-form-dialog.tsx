"use client"

import { useState, useEffect, useMemo, useCallback } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { 
    Dialog, 
    DialogContent, 
    DialogDescription, 
    DialogFooter, 
    DialogHeader, 
    DialogTitle, 
    DialogTrigger 
} from "@/components/ui/dialog";
import { 
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@/components/ui/select";
import { useLanguageStore } from "@/zustand/language-tranlator";
import { useCan } from "@/zustand/permission-store";
import { useToast } from "@/hook/useToast";
import { Plus, Edit, Calendar, Home, Search } from "lucide-react";
import { 
    createUtilityUsage, 
    updateUtilityUsage 
} from "../api/api-utility-usage";
import { currentManagerRoomApi } from "../../QuanLyPhong/api/api-quan-ly-phong";
import { getAllContracts } from "@/module/QuanLyHopDongPhong/api/api-quan-ly-hop-dong";
import { getContractServices } from "@/module/QuanLyHopDongPhong/api/api-contract-services";

import type { UtilityUsageDetail, UtilityUsageRequest, UtilityUsageResponse } from "../types/utility-usage-types";
import type { ContractService } from "../types/dich-vu-types";

interface UtilityUsageFormDialogProps {
    utilityUsage?: UtilityUsageResponse;
    onSuccess?: () => void;
    mode?: 'create' | 'edit';
    children?: React.ReactNode;
}

interface Room {
    maPhong: number;
    hoTenQuanLy: string;
    maQuanLy: number;
    tenPhong: string;
    loaiPhong: string;
    diaChi: string;
    chieuDai: number;
    chieuRong: number;
    vatDung: string;
    giaThueCoBan: number;
    trangThai: string;
}

export default function UtilityUsageFormDialog({ 
    utilityUsage, 
    onSuccess, 
    mode = 'create',
    children 
}: UtilityUsageFormDialogProps) {
    const { language } = useLanguageStore();
    const canReadRooms = useCan("rooms.read");
    const { showSuccess, showError } = useToast();
    const [open, setOpen] = useState(false);
    const [isSubmitting, setIsSubmitting] = useState(false);
    const [rooms, setRooms] = useState<Room[]>([]);
    const [isLoadingRooms, setIsLoadingRooms] = useState(false);
    const [roomSearchQuery, setRoomSearchQuery] = useState("");
    const [contractServices, setContractServices] = useState<ContractService[]>([]);
    const [detailValues, setDetailValues] = useState<Record<number, UtilityUsageDetail>>({});
    const [isLoadingServices, setIsLoadingServices] = useState(false);
    const [servicesReady, setServicesReady] = useState(false);

    const [formData, setFormData] = useState<UtilityUsageRequest>({
        maPhong: utilityUsage?.maPhong || 0,
        thangNam: utilityUsage?.thangNam || new Date().toISOString().slice(0, 7) + '-01',
        chiSoDienCu: utilityUsage?.chiSoDienCu || 0,
        chiSoDienMoi: utilityUsage?.chiSoDienMoi || 0,
        chiSoNuocCu: utilityUsage?.chiSoNuocCu || 0,
        chiSoNuocMoi: utilityUsage?.chiSoNuocMoi || 0,
        trangThai: utilityUsage?.trangThai || 'hoatDong'
    });

    const [errors, setErrors] = useState<Record<string, string>>({});

    // Filter rooms based on search query
    const filteredRooms = useMemo(() => {
        if (!roomSearchQuery.trim()) {
            return rooms;
        }
        
        const query = roomSearchQuery.toLowerCase();
        return rooms.filter(room => {
            const roomId = String(room.maPhong).toLowerCase();
            const roomName = String(room.tenPhong || '').toLowerCase();
            const address = String(room.diaChi || '').toLowerCase();
            
            return roomId.includes(query) ||
                   roomName.includes(query) ||
                   address.includes(query);
        });
    }, [roomSearchQuery, rooms]);

    const loadRooms = useCallback(async () => {
        try {
            setIsLoadingRooms(true);
            const response = await currentManagerRoomApi.getAllRoomsActivePaged(0, 1000);
            if (response.data && Array.isArray(response.data.content)) {
                setRooms(response.data.content);
            }
        } catch (error) {
            console.error("Error loading rooms:", error);
            showError(language === "vi" ? "Không thể tải danh sách phòng" : "Failed to load rooms");
        } finally {
            setIsLoadingRooms(false);
        }
    }, [language, showError]);

    // Load rooms when dialog opens
    useEffect(() => {
        // Danh sách phòng cần rooms.read; không có quyền thì không gọi để tránh lỗi 403.
        if (open && mode === 'create' && canReadRooms) {
            void loadRooms();
        }
    }, [open, mode, loadRooms, canReadRooms]);

    useEffect(() => {
        if (!open || !formData.maPhong) return;
        let current = true;
        const loadContractServices = async () => {
            setIsLoadingServices(true);
            setServicesReady(false);
            try {
                if (mode === "edit" && utilityUsage?.chiTietDichVu?.length) {
                    const historicalServices = utilityUsage.chiTietDichVu.map((detail) => {
                        if (!detail.kieuTinh) {
                            throw new Error(`Missing billing type for service ${detail.maDichVu}`);
                        }
                        return {
                            maDichVu: detail.maDichVu,
                            tenDichVu: detail.tenDichVu || `#${detail.maDichVu}`,
                            donViTinh: detail.donViTinh || "",
                            kieuTinh: detail.kieuTinh,
                            donGiaThoaThuan: 0,
                            soLuongMacDinh: detail.soLuong,
                            trangThai: "hoatDong",
                            trangThaiDichVu: "daNgung",
                        };
                    }).filter((service) => service.kieuTinh !== "CO_DINH");
                    if (!current) return;
                    setContractServices(historicalServices);
                    setDetailValues(Object.fromEntries(utilityUsage.chiTietDichVu.map((detail) => [detail.maDichVu, {
                        ...detail,
                        soLuong: detail.soLuong == null ? undefined : Number(detail.soLuong),
                        chiSoCu: detail.chiSoCu == null ? undefined : Number(detail.chiSoCu),
                        chiSoMoi: detail.chiSoMoi == null ? undefined : Number(detail.chiSoMoi),
                    }])));
                    setServicesReady(true);
                    return;
                }
                const contractsResult = await getAllContracts();
                const contract = contractsResult.data?.find((item) =>
                    Number(item.maPhong) === formData.maPhong
                    && ["hoatDong", "active"].includes(item.trangThai || ""),
                );
                if (!contract?.maHopDongPhong) {
                    setContractServices([]);
                    setDetailValues({});
                    showError(language === "vi" ? "Phòng chưa có hợp đồng đang hoạt động." : "This room has no active contract.");
                    return;
                }
                const services = await getContractServices(Number(contract.maHopDongPhong));
                if (!current) return;
                const billable = services.filter((service) => service.trangThai === "hoatDong" && service.kieuTinh !== "CO_DINH");
                const existing = new Map((utilityUsage?.chiTietDichVu || []).map((detail) => [detail.maDichVu, detail]));
                const next: Record<number, UtilityUsageDetail> = {};
                for (const service of billable) {
                    const old = existing.get(service.maDichVu);
                    const legacyOld = service.tenDichVu.toLocaleLowerCase().includes("điện")
                        ? utilityUsage?.chiSoDienCu
                        : service.tenDichVu.toLocaleLowerCase().includes("nước") ? utilityUsage?.chiSoNuocCu : undefined;
                    const legacyNew = service.tenDichVu.toLocaleLowerCase().includes("điện")
                        ? utilityUsage?.chiSoDienMoi
                        : service.tenDichVu.toLocaleLowerCase().includes("nước") ? utilityUsage?.chiSoNuocMoi : undefined;
                    next[service.maDichVu] = {
                        maDichVu: service.maDichVu,
                        tenDichVu: service.tenDichVu,
                        donViTinh: service.donViTinh,
                        ...(service.kieuTinh === "SO_LUONG"
                            ? { soLuong: old?.soLuong == null ? Number(service.soLuongMacDinh ?? 1) : Number(old.soLuong) }
                            : {
                                    chiSoCu: old?.chiSoCu == null ? legacyOld ?? 0 : Number(old.chiSoCu),
                                    chiSoMoi: old?.chiSoMoi == null ? legacyNew ?? 0 : Number(old.chiSoMoi),
                            }),
                    };
                }
                setContractServices(billable);
                setDetailValues(next);
                setServicesReady(true);
            } catch (error) {
                if (current) {
                    setContractServices([]);
                    setDetailValues({});
                    showError(error instanceof Error ? error.message : (language === "vi" ? "Không thể tải dịch vụ hợp đồng." : "Could not load contract services."));
                }
            } finally {
                if (current) setIsLoadingServices(false);
            }
        };
        void loadContractServices();
        return () => { current = false; };
    }, [open, formData.maPhong, formData.thangNam, mode, utilityUsage, language, showError]);

    // Reset form when dialog closes
    useEffect(() => {
        if (!open) {
            if (mode === 'edit' && utilityUsage) {
                setFormData({
                    maPhong: utilityUsage.maPhong,
                    thangNam: utilityUsage.thangNam,
                    chiSoDienCu: utilityUsage.chiSoDienCu,
                    chiSoDienMoi: utilityUsage.chiSoDienMoi,
                    chiSoNuocCu: utilityUsage.chiSoNuocCu,
                    chiSoNuocMoi: utilityUsage.chiSoNuocMoi,
                    trangThai: utilityUsage.trangThai
                });
            } else {
                setFormData({
                    maPhong: 0,
                    thangNam: new Date().toISOString().slice(0, 7) + '-01',
                    chiSoDienCu: 0,
                    chiSoDienMoi: 0,
                    chiSoNuocCu: 0,
                    chiSoNuocMoi: 0,
                    trangThai: 'hoatDong'
                });
            }
            setErrors({});
            setRoomSearchQuery(''); // Reset search query when dialog closes
            setContractServices([]);
            setDetailValues({});
            setIsLoadingServices(false);
            setServicesReady(false);
        }
    }, [open, mode, utilityUsage]);

    const validateForm = () => {
        const newErrors: Record<string, string> = {};
        
        if (!formData.maPhong) {
            newErrors.maPhong = language === 'vi' ? 'Vui lòng chọn phòng' : 'Please select a room';
        }
        
        if (!formData.thangNam) {
            newErrors.thangNam = language === 'vi' ? 'Vui lòng chọn tháng/năm' : 'Please select month/year';
        }
        
        for (const service of contractServices) {
            const detail = detailValues[service.maDichVu];
            if (service.kieuTinh === "SO_LUONG" && (detail?.soLuong == null || detail.soLuong < 0)) {
                newErrors[`service-${service.maDichVu}`] = language === "vi" ? `Nhập số lượng hợp lệ cho ${service.tenDichVu}.` : `Enter a valid quantity for ${service.tenDichVu}.`;
            }
            if (service.kieuTinh === "CHI_SO" && (detail?.chiSoCu == null || detail.chiSoMoi == null || detail.chiSoCu < 0 || detail.chiSoMoi < detail.chiSoCu)) {
                newErrors[`service-${service.maDichVu}`] = language === "vi" ? `Chỉ số của ${service.tenDichVu} không hợp lệ.` : `Readings for ${service.tenDichVu} are invalid.`;
            }
        }

        setErrors(newErrors);
        return Object.keys(newErrors).length === 0;
    };

    const handleSubmit = async (e: React.FormEvent) => {
        e.preventDefault();
        
        if (!validateForm()) {
            showError(language === 'vi' ? 'Vui lòng kiểm tra lại thông tin' : 'Please check the form data');
            return;
        }

        try {
            setIsSubmitting(true);
            const readingFor = (name: string, field: "chiSoCu" | "chiSoMoi") => {
                const service = contractServices.find((item) => item.tenDichVu.toLocaleLowerCase().includes(name));
                const value = service ? detailValues[service.maDichVu]?.[field] : undefined;
                return value == null ? undefined : Math.round(value);
            };
            const request: UtilityUsageRequest = {
                ...formData,
                chiSoDienCu: readingFor("điện", "chiSoCu") ?? formData.chiSoDienCu,
                chiSoDienMoi: readingFor("điện", "chiSoMoi") ?? formData.chiSoDienMoi,
                chiSoNuocCu: readingFor("nước", "chiSoCu") ?? formData.chiSoNuocCu,
                chiSoNuocMoi: readingFor("nước", "chiSoMoi") ?? formData.chiSoNuocMoi,
                chiTietDichVu: Object.values(detailValues),
            };
            
            if (mode === 'edit' && utilityUsage) {
                await updateUtilityUsage(utilityUsage.id, request);
                showSuccess(language === 'vi' ? 'Cập nhật thành công' : 'Updated successfully');
            } else {
                await createUtilityUsage(request);
                showSuccess(language === 'vi' ? 'Thêm mới thành công' : 'Created successfully');
            }
            
            setOpen(false);
            onSuccess?.();
        } catch (error) {
            console.error('Error submitting form:', error);
            const errorMessage = error instanceof Error ? error.message : '';
            
            if (errorMessage.includes('already exists') || errorMessage.includes('đã tồn tại')) {
                showError(language === 'vi' 
                    ? 'Chỉ số điện nước cho phòng này trong tháng đã tồn tại' 
                    : 'Utility readings for this room and month already exist');
            } else {
                showError(language === 'vi' 
                    ? 'Có lỗi xảy ra, vui lòng thử lại' 
                    : 'An error occurred, please try again');
            }
        } finally {
            setIsSubmitting(false);
        }
    };

    const handleInputChange = <K extends keyof UtilityUsageRequest>(field: K, value: UtilityUsageRequest[K]) => {
        setFormData(prev => ({ ...prev, [field]: value }));
        // Clear error when user starts typing
        if (errors[field]) {
            setErrors(prev => ({ ...prev, [field]: '' }));
        }
    };

    const getSelectedRoom = () => {
        return rooms.find(room => room.maPhong === formData.maPhong);
    };

    const updateDetail = (service: ContractService, field: "soLuong" | "chiSoCu" | "chiSoMoi", value: string) => {
        setDetailValues((previous) => ({
            ...previous,
            [service.maDichVu]: {
                ...previous[service.maDichVu],
                maDichVu: service.maDichVu,
                [field]: value === "" ? undefined : Number(value),
            },
        }));
        setErrors((previous) => ({ ...previous, [`service-${service.maDichVu}`]: "" }));
    };

    return (
        <Dialog open={open} onOpenChange={setOpen}>
            <DialogTrigger asChild>
                {children || (
                    <Button className="bg-gradient-to-r from-blue-500 to-indigo-600 hover:from-blue-600 hover:to-indigo-700">
                        <Plus className="h-4 w-4 mr-2" />
                        {language === 'vi' ? 'Thêm chỉ số' : 'Add Reading'}
                    </Button>
                )}
            </DialogTrigger>
            <DialogContent className="sm:max-w-[1200px] max-h-[90vh] overflow-y-auto bg-gradient-to-br from-white via-slate-50 to-blue-50/30 backdrop-blur-sm border-0 shadow-2xl">
                <DialogHeader className="pb-6">
                    <DialogTitle className="flex items-center gap-3 text-2xl font-bold text-gray-900 tracking-tight">
                        <div className="relative h-10 w-10 bg-gradient-to-br from-blue-500 to-indigo-600 rounded-xl flex items-center justify-center shadow-lg">
                            {mode === 'edit' ? <Edit className="h-6 w-6 text-white" /> : <Plus className="h-6 w-6 text-white" />}
                            <div className="absolute inset-0 rounded-xl bg-gradient-to-br from-blue-400/20 to-transparent"></div>
                        </div>
                        {mode === 'edit'
                            ? (language === 'vi' ? 'Chỉnh sửa chỉ số' : 'Edit Utility Reading')
                            : (language === 'vi' ? 'Thêm chỉ số điện nước' : 'Add Utility Reading')
                        }
                    </DialogTitle>
                    <DialogDescription className="text-gray-600 text-base leading-relaxed ml-13">
                        {mode === 'edit'
                            ? (language === 'vi' ? 'Cập nhật thông tin chỉ số điện nước.' : 'Update utility meter readings.')
                            : (language === 'vi' ? 'Nhập chỉ số điện nước cho phòng.' : 'Enter utility meter readings for the room.')
                        }
                    </DialogDescription>
                </DialogHeader>

                <form onSubmit={handleSubmit} className="space-y-6">
                    <div className="flex flex-col lg:flex-row gap-8">
                        {/* Left Panel - Room Selection (50% width) */}
                        <div className="lg:w-1/2 space-y-6">
                            {mode === 'create' ? (
                                <div className="space-y-4">
                                    <Label className="font-semibold text-gray-700 flex items-center gap-2 text-lg">
                                        <Home className="h-5 w-5" />
                                        {language === 'vi' ? 'Chọn phòng' : 'Select Room'} <span className="text-red-500">*</span>
                                    </Label>
                                    
                                    {/* Room Search Input */}
                                    <div className="space-y-3">
                                        <div className="relative">
                                            <Search className="absolute left-4 top-1/2 transform -translate-y-1/2 h-4 w-4 text-gray-400" />
                                            <Input
                                                placeholder={language === 'vi' ? 'Tìm kiếm theo mã phòng, tên phòng...' : 'Search by room ID, room name...'}
                                                value={roomSearchQuery}
                                                onChange={(e) => setRoomSearchQuery(e.target.value)}
                                                className="pl-12 pr-4 py-3 border-2 border-gray-200 rounded-xl focus:border-blue-500 focus:ring-4 focus:ring-blue-100 transition-all duration-200 bg-white/80 backdrop-blur-sm"
                                            />
                                        </div>
                                    </div>

                                    {/* Room Selection Dropdown */}
                                    <Select
                                        value={formData.maPhong.toString()}
                                        onValueChange={(value) => handleInputChange('maPhong', parseInt(value))}
                                        disabled={isLoadingRooms}
                                    >
                                        <SelectTrigger className="border-2 border-gray-200 rounded-xl focus:border-blue-500 focus:ring-4 focus:ring-blue-100 transition-all duration-200 bg-white/80 backdrop-blur-sm h-12">
                                            <SelectValue placeholder={language === 'vi' ? 'Chọn phòng' : 'Select room'} />
                                        </SelectTrigger>
                                        <SelectContent className="max-h-60 overflow-y-auto">
                                            {isLoadingRooms ? (
                                                <SelectItem value="loading" disabled>
                                                    {language === 'vi' ? 'Đang tải...' : 'Loading...'}
                                                </SelectItem>
                                            ) : filteredRooms.length > 0 ? (
                                                filteredRooms.map((room) => (
                                                    <SelectItem key={room.maPhong} value={room.maPhong.toString()}>
                                                        <div className="flex items-center gap-2">
                                                            <span className="font-medium">{room.tenPhong}</span>
                                                            <span className="text-xs text-gray-500">#{room.maPhong}</span>
                                                            {room.diaChi && (
                                                                <span className="text-xs text-gray-500">• {room.diaChi}</span>
                                                            )}
                                                        </div>
                                                    </SelectItem>
                                                ))
                                            ) : (
                                                <SelectItem value="no-rooms" disabled>
                                                    {language === 'vi' ? 'Không tìm thấy phòng nào' : 'No rooms found'}
                                                </SelectItem>
                                            )}
                                        </SelectContent>
                                    </Select>
                                    
                                    {/* Search Results Counter */}
                                    {roomSearchQuery.trim() && (
                                        <p className="text-xs text-gray-500 flex items-center gap-1">
                                            <Search className="h-3 w-3" />
                                            {language === 'vi' 
                                                ? `Tìm thấy ${filteredRooms.length} phòng`
                                                : `Found ${filteredRooms.length} room${filteredRooms.length !== 1 ? 's' : ''}`
                                            }
                                        </p>
                                    )}

                                    {/* Selected Room Preview */}
                                    {formData.maPhong && getSelectedRoom() && (
                                        <div className="mt-4 p-4 bg-gradient-to-r from-blue-50 to-indigo-50 border border-blue-200 rounded-xl">
                                            <h4 className="text-sm font-semibold text-gray-700 mb-2 flex items-center gap-1">
                                                <Home className="h-4 w-4" />
                                                {language === 'vi' ? 'Phòng đã chọn' : 'Selected Room'}
                                            </h4>
                                            <div className="space-y-1">
                                                <p className="text-sm font-medium text-gray-900">{getSelectedRoom()?.tenPhong}</p>
                                                <p className="text-xs text-gray-600">ID: #{getSelectedRoom()?.maPhong}</p>
                                                {getSelectedRoom()?.diaChi && (
                                                    <p className="text-xs text-gray-600">{getSelectedRoom()?.diaChi}</p>
                                                )}
                                                <p className="text-xs text-gray-600">{language === 'vi' ? 'Loại phòng:' : 'Room Type:'} {getSelectedRoom()?.loaiPhong}</p>
                                            </div>
                                        </div>
                                    )}
                                    
                                    {errors.maPhong && <p className="text-xs text-red-500 font-medium">{errors.maPhong}</p>}
                                </div>
                            ) : (
                                /* Selected Room Display (for edit mode) */
                                <div className="space-y-3">
                                    <Label className="text-sm font-semibold text-gray-700 flex items-center gap-2">
                                        <Home className="h-5 w-5" />
                                        {language === 'vi' ? 'Phòng' : 'Room'}
                                    </Label>
                                    <div className="p-4 bg-gradient-to-r from-gray-50 to-slate-50 border border-gray-200 rounded-xl">
                                        <span className="font-medium text-gray-900 text-lg">{utilityUsage?.tenPhong}</span>
                                        <p className="text-sm text-gray-600 mt-1">ID: #{utilityUsage?.maPhong}</p>
                                    </div>
                                </div>
                            )}
                        </div>

                        {/* Right Panel - Form Fields (50% width) */}
                        <div className="lg:w-1/2 space-y-6">
                            {/* Month/Year Selection */}
                            <div className="space-y-3">
                                <Label className="text-sm font-semibold text-gray-700 flex items-center gap-2">
                                    <Calendar className="h-4 w-4" />
                                    {language === 'vi' ? 'Tháng/Năm' : 'Month/Year'} <span className="text-red-500">*</span>
                                </Label>
                                <Input
                                    type="month"
                                    value={formData.thangNam.slice(0, 7)}
                                    onChange={(e) => handleInputChange('thangNam', e.target.value + '-01')}
                                    className="border-2 border-gray-200 rounded-xl focus:border-purple-500 focus:ring-4 focus:ring-purple-100 transition-all duration-200 bg-white/80 backdrop-blur-sm"
                                />
                                {errors.thangNam && <p className="text-xs text-red-500 font-medium">{errors.thangNam}</p>}
                            </div>

                            {isLoadingServices ? (
                                <p className="text-sm text-muted-foreground">{language === "vi" ? "Đang tải dịch vụ theo hợp đồng..." : "Loading contract services..."}</p>
                            ) : contractServices.length === 0 ? (
                                <p className="rounded-lg border bg-slate-50 p-4 text-sm text-muted-foreground">
                                    {language === "vi" ? "Hợp đồng không có dịch vụ tính theo số lượng hoặc chỉ số." : "The contract has no quantity- or meter-based services."}
                                </p>
                            ) : contractServices.map((service) => {
                                const detail = detailValues[service.maDichVu];
                                return (
                                    <div key={service.maDichVu} className="space-y-4 rounded-xl border bg-white p-4 shadow-sm">
                                        <div>
                                            <h3 className="font-bold text-base text-gray-900">{service.tenDichVu}</h3>
                                            <p className="text-xs text-muted-foreground">{service.donViTinh}</p>
                                        </div>
                                        {service.kieuTinh === "SO_LUONG" ? (
                                            <div className="space-y-2">
                                                <Label>{language === "vi" ? "Số lượng thực tế kỳ này" : "Actual quantity this period"}</Label>
                                                <Input
                                                    type="number"
                                                    min="0"
                                                    step="0.01"
                                                    value={detail?.soLuong ?? ""}
                                                    required
                                                    onChange={(event) => updateDetail(service, "soLuong", event.target.value)}
                                                />
                                            </div>
                                        ) : (
                                            <div className="grid grid-cols-2 gap-3">
                                                <div className="space-y-2">
                                                    <Label>{language === "vi" ? "Chỉ số cũ" : "Previous reading"}</Label>
                                                    <Input
                                                        type="number"
                                                        min="0"
                                                        step="0.01"
                                                        required
                                                        value={detail?.chiSoCu ?? ""}
                                                        onChange={(event) => updateDetail(service, "chiSoCu", event.target.value)}
                                                    />
                                                </div>
                                                <div className="space-y-2">
                                                    <Label>{language === "vi" ? "Chỉ số mới" : "Current reading"}</Label>
                                                    <Input
                                                        type="number"
                                                        min="0"
                                                        step="0.01"
                                                        required
                                                        value={detail?.chiSoMoi ?? ""}
                                                        onChange={(event) => updateDetail(service, "chiSoMoi", event.target.value)}
                                                    />
                                                </div>
                                                {detail?.chiSoCu != null && detail.chiSoMoi != null && detail.chiSoMoi >= detail.chiSoCu && (
                                                    <p className="col-span-2 text-xs text-muted-foreground">
                                                        {language === "vi" ? "Tiêu thụ:" : "Consumption:"} {(detail.chiSoMoi - detail.chiSoCu).toLocaleString()} {service.donViTinh}
                                                    </p>
                                                )}
                                            </div>
                                        )}
                                        {errors[`service-${service.maDichVu}`] && <p className="text-xs text-red-500">{errors[`service-${service.maDichVu}`]}</p>}
                                    </div>
                                );
                            })}
                        </div>
                    </div>

                    <DialogFooter className="gap-3 pt-6 border-t border-gray-200">
                        <Button 
                            type="button" 
                            variant="outline" 
                            onClick={() => setOpen(false)}
                            disabled={isSubmitting || isLoadingServices || !servicesReady}
                            className="border-2 border-gray-300 hover:border-gray-400 rounded-xl py-3 font-semibold transition-all duration-200 flex-1 lg:flex-none"
                        >
                            {language === 'vi' ? 'Hủy' : 'Cancel'}
                        </Button>
                        <Button 
                            type="submit" 
                            disabled={isSubmitting || isLoadingServices || !servicesReady}
                            className="bg-gradient-to-r from-blue-500 to-indigo-600 hover:from-blue-600 hover:to-indigo-700 text-white border-0 rounded-xl py-3 px-6 font-semibold shadow-lg hover:shadow-xl transition-all duration-200 flex-1 lg:flex-none"
                        >
                            {isSubmitting 
                                ? (language === 'vi' ? 'Đang xử lý...' : 'Processing...')
                                : mode === 'edit'
                                    ? (language === 'vi' ? 'Cập nhật' : 'Update')
                                    : (language === 'vi' ? 'Thêm mới' : 'Create')
                            }
                        </Button>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}