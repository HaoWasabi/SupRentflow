"use client"

/* eslint-disable @next/next/no-img-element -- ảnh Cloudinary đã tối ưu qua URL biến đổi */

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader } from "@/components/ui/card";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { useLanguageStore } from "@/zustand/language-tranlator";
import { useTaiKhoanStore } from "@/zustand/taikhoan-store";
import { useCan } from "@/zustand/permission-store";
import { Edit, Eye, Trash2, MapPin, Ruler, Package, User, DollarSign, Building, MoreHorizontal, Users, Sparkles, ImagePlus, Images } from "lucide-react";
import { useState } from "react";
import { Room } from "../types/room-types";
import { RoomFormAsDialog } from "./room-form-as-dialog";
import { useToast } from "@/hook/useToast";
import { Toast } from "@/components/toast";
import { roomApi } from "../api/api-quan-ly-phong";
import { RoomPriceRecommendationDialog } from "./room-price-recommendation-dialog";
import RoomImagesDialog from "./room-images-dialog";
import RoomDetailsView from "./room-details-view";
import { cloudinaryThumb } from "../api/api-quan-ly-phong";
import { floorLabel, sharingLabel } from "../utils/room-detail-labels";


interface RoomCardProps {
    room: Room;
    onUpdate?: () => void;
    onDelete?: () => void;
}

export default function RoomCardComponent({ room, onUpdate, onDelete }: RoomCardProps) {
    const { language } = useLanguageStore();
    const { taiKhoan } = useTaiKhoanStore();
    const [isDeleting, setIsDeleting] = useState(false);
    const [deleteDialogOpen, setDeleteDialogOpen] = useState(false);
    const [viewDialogOpen, setViewDialogOpen] = useState(false);
    const [priceRecommendationOpen, setPriceRecommendationOpen] = useState(false);
    const [imagesOpen, setImagesOpen] = useState(false);
    const { toast, showSuccess, showError, removeToast } = useToast();
    const canUpdateRoom = useCan("rooms.update");
    const canArchiveRoom = useCan("rooms.archive");
    const canAnalyzePrice = useCan("pricing.analyze");

    // Helper function to get manager information
    const getManagerInfo = () => {
        // Debug logging to understand the data structure
        console.log('Room data:', { 
            managerName: room.managerName, 
            managerId: room.managerId,
            fullRoom: room 
        });
        
        // First, try to use room's manager data if available
        if (room.managerName && room.managerName.trim() !== '') {
            return {
                name: room.managerName.trim(),
                id: room.managerId || null
            };
        }
        
        // If only manager ID is available, try to use it with current user context
        if (room.managerId && taiKhoan && room.managerId === taiKhoan.maTaiKhoan) {
            return {
                name: taiKhoan.hoTen || 'Current Manager',
                id: room.managerId
            };
        }
        
        // If we have manager ID but no name, show the ID
        if (room.managerId) {
            return {
                name: `Manager #${room.managerId}`,
                id: room.managerId
            };
        }
        
        // Final fallback to current user if in SAAS environment
        if (taiKhoan) {
            return {
                name: taiKhoan.hoTen || 'Current Manager',
                id: taiKhoan.maTaiKhoan || null
            };
        }
        
        return {
            name: 'Unknown Manager',
            id: null
        };
    };

    // Helper function to get status badge
    const getStatusBadge = () => {
        const statusConfig = {
            'phongTrong': {
                variant: 'default' as const,
                className: 'bg-gradient-to-r from-emerald-500 to-green-500 text-white border-0 px-3 py-1 text-xs font-semibold shadow-lg shadow-green-200',
                text: language === 'vi' ? 'Phòng trống' : 'Available',
                icon: <div className="w-2 h-2 rounded-full bg-white/80 mr-1"></div>
            },
            'hoatDong': {
                variant: 'secondary' as const,
                className: 'bg-gradient-to-r from-blue-500 to-indigo-500 text-white border-0 px-3 py-1 text-xs font-semibold shadow-lg shadow-blue-200',
                text: language === 'vi' ? 'Đã thuê' : 'Occupied',
                icon: <div className="w-2 h-2 rounded-full bg-white/80 mr-1"></div>
            },
            'baoTri': {
                variant: 'destructive' as const,
                className: 'bg-gradient-to-r from-orange-500 to-red-500 text-white border-0 px-3 py-1 text-xs font-semibold shadow-lg shadow-orange-200',
                text: language === 'vi' ? 'Bảo trì' : 'Maintenance',
                icon: <div className="w-2 h-2 rounded-full bg-white/60 mr-1"></div>
            }
        };

        const config = statusConfig[room.roomStatus as keyof typeof statusConfig];
        
        if (config) {
            return (
                <Badge variant={config.variant} className={config.className}>
                    <div className="flex items-center gap-1">
                        {config.icon}
                        {config.text}
                    </div>
                </Badge>
            );
        }

        // Fallback for any unexpected values
        return (
            <Badge variant="outline" className="bg-gradient-to-r from-gray-400 to-slate-500 text-white border-0 px-3 py-1 text-xs font-semibold">
                {room.roomStatus || (language === 'vi' ? 'Không xác định' : 'Unknown')}
            </Badge>
        );
    };

    const formatPrice = (price: number) => {
        return new Intl.NumberFormat('vi-VN').format(price);
    };

    // Helper function to translate room type
    const translateRoomType = (roomType: string) => {
        const roomTypeTranslations: { [key: string]: { vi: string; en: string } } = {
            'Phòng trống': {
                vi: 'Phòng trống',
                en: 'Available'
            },
            'Phòng có nội thất': {
                vi: 'Phòng có nội thất',
                en: 'Furnished'
            }
        };

        const translation = roomTypeTranslations[roomType];
        if (translation) {
            return language === 'vi' ? translation.vi : translation.en;
        }
        
        // Fallback: return the original value if no translation found
        return roomType;
    };

    // Delete room function using actual API
    const deleteRoom = async (roomId: number) => {
        const response = await roomApi.deleteRoom(roomId);
        
        // Check if response contains an error
        if ('error' in response) {
            return { success: false, error: response.error };
        }
        
        // Success case
        return { success: response.message === "success" || true };
    };

    return (
        <>
            <Card className="w-full min-w-0 hover:shadow-2xl transition-shadow duration-300 border-0 rounded-2xl bg-gradient-to-br from-white via-slate-50 to-indigo-50/30 backdrop-blur-sm">
                <CardHeader className="pb-4">
                    <div className="flex flex-wrap items-start justify-between gap-2">
                        <div className="flex min-w-0 flex-col space-y-2">
                            <div className="flex items-center gap-3">
                                <div className="shrink-0 p-2 bg-gradient-to-br from-indigo-500 to-purple-600 rounded-xl shadow-lg">
                                    <Building className="h-5 w-5 text-white" aria-hidden="true" />
                                </div>
                                <h3 className="truncate text-xl font-bold text-gray-900 tracking-tight">
                                    {room.name}
                                </h3>
                            </div>
                            <div className="flex items-center gap-2 text-sm text-gray-600 ml-12 whitespace-nowrap">
                                <Package className="h-4 w-4 shrink-0" aria-hidden="true" />
                                <span>{language === 'vi' ? 'Mã phòng:' : 'Room ID:'} {room.room_id}</span>
                            </div>
                        </div>
                        
                        <div className="flex shrink-0 items-center gap-3">
                            {getStatusBadge()}
                        </div>
                    </div>
                </CardHeader>
                
                <CardContent className="space-y-4 pt-0">
                    {/* Ảnh đại diện (bấm để quản lý ảnh) */}
                    <button
                        type="button"
                        onClick={() => setImagesOpen(true)}
                        className="group relative block w-full overflow-hidden rounded-xl border border-gray-100 bg-gray-50"
                        aria-label={language === 'vi' ? `Xem ảnh phòng ${room.name}` : `View images of room ${room.name}`}
                    >
                        {room.coverImage ? (
                            <img
                                src={cloudinaryThumb(room.coverImage, 640, 360)}
                                alt={language === 'vi' ? `Ảnh phòng ${room.name}` : `Room ${room.name}`}
                                className="aspect-video w-full object-cover"
                                loading="lazy"
                            />
                        ) : (
                            <div className="flex aspect-video w-full flex-col items-center justify-center gap-1 text-sm text-gray-400 group-hover:text-indigo-500">
                                {canUpdateRoom ? (
                                    <>
                                        <ImagePlus className="h-7 w-7" aria-hidden="true" />
                                        {language === 'vi' ? 'Thêm ảnh phòng' : 'Add room photos'}
                                    </>
                                ) : (
                                    <>
                                        <Images className="h-7 w-7" aria-hidden="true" />
                                        {language === 'vi' ? 'Chưa có ảnh phòng' : 'No room photos'}
                                    </>
                                )}
                            </div>
                        )}
                        {room.imageCount > 0 && (
                            <span className="absolute bottom-2 right-2 inline-flex items-center gap-1 rounded-full bg-black/60 px-2 py-0.5 text-xs text-white">
                                <Images className="h-3 w-3" aria-hidden="true" />
                                {room.imageCount}
                            </span>
                        )}
                    </button>

                    {/* Thông tin nổi bật */}
                    {(room.details.viTriTang != null || room.details.soLuongXe != null || room.details.toilet || room.amenities.length > 0) && (
                        <div className="flex flex-wrap gap-1.5 text-xs">
                            {room.details.viTriTang != null && (
                                <span className="rounded-full bg-sky-50 px-2 py-0.5 font-medium text-sky-700">
                                    {floorLabel(room.details.viTriTang, language)}
                                </span>
                            )}
                            {room.details.soLuongXe != null && (
                                <span className="rounded-full bg-violet-50 px-2 py-0.5 font-medium text-violet-700">
                                    {room.details.soLuongXe} {language === 'vi' ? 'xe' : 'vehicles'}
                                </span>
                            )}
                            {room.details.toilet && (
                                <span className="rounded-full bg-amber-50 px-2 py-0.5 font-medium text-amber-700">
                                    Toilet {sharingLabel(room.details.toilet, language).toLowerCase()}
                                </span>
                            )}
                            {room.amenities.slice(0, 4).map((a) => (
                                <span key={a.maTienNghi} className="rounded-full bg-emerald-50 px-2 py-0.5 text-emerald-700">
                                    {a.tenTienNghi}
                                </span>
                            ))}
                            {room.amenities.length > 4 && (
                                <span className="rounded-full bg-gray-100 px-2 py-0.5 text-gray-600">
                                    +{room.amenities.length - 4}
                                </span>
                            )}
                        </div>
                    )}

                    {/* Summary Information */}
                    <div className="bg-white rounded-xl p-4 border border-blue-100 shadow-sm">
                        <div className="flex items-center gap-2 mb-3">
                            <div className="w-2 h-2 rounded-full bg-gradient-to-r from-blue-500 to-indigo-500"></div>
                            <h4 className="font-bold text-sm text-gray-900">
                                {language === 'vi' ? 'Thông tin tóm tắt' : 'Summary Information'}
                            </h4>
                        </div>
                        <div className="grid grid-cols-2 gap-3">
                            {/* Price Display */}
                            <div className="bg-gradient-to-br from-emerald-50 to-green-50 rounded-lg p-3 border border-emerald-100 min-w-0">
                                <div className="flex items-center gap-1.5 text-xs">
                                    <DollarSign className="h-3 w-3 shrink-0 text-emerald-600" aria-hidden="true" />
                                    <span className="text-emerald-700 font-medium">
                                        {language === 'vi' ? 'Giá thuê' : 'Rent'}
                                    </span>
                                </div>
                                <div className="mt-1 text-sm">
                                    <span className="text-emerald-800 font-semibold whitespace-nowrap">
                                        {formatPrice(room.baseRent)} VND
                                    </span>
                                </div>
                            </div>
                            
                            {/* Dimensions Display */}
                            {/* <div className="bg-gradient-to-br from-purple-50 to-pink-50 rounded-lg p-3 border border-purple-100">
                                <div className="flex items-center gap-2 text-xs">
                                    <Ruler className="h-3 w-3 text-purple-600" />
                                    <span className="text-purple-600 font-medium">
                                        {language === 'vi' ? 'Kích thước:' : 'Size:'}
                                    </span>
                                    <span className="text-purple-800 font-semibold">
                                        {(room.width * room.height).toFixed(1)} m²
                                    </span>
                                </div>
                            </div> */}

                            {/* Maximum Tenants Display */}
                            <div className="bg-gradient-to-br from-blue-50 to-indigo-50 rounded-lg p-3 border border-blue-100 min-w-0">
                                <div className="flex items-center gap-1.5 text-xs">
                                    <Users className="h-3 w-3 shrink-0 text-blue-600" aria-hidden="true" />
                                    <span className="text-blue-700 font-medium">
                                        {language === 'vi' ? 'Tối đa' : 'Max'}
                                    </span>
                                </div>
                                <div className="mt-1 text-sm">
                                    <span className="text-blue-800 font-semibold whitespace-nowrap">
                                        {room.maxTenants || 4} {language === 'vi' ? 'người' : 'people'}
                                    </span>
                                </div>
                            </div>
                        </div>
                    </div>

                    {/* Action Buttons */}
                    <div>
                        <div className="flex items-center gap-2">
                            <div className="flex w-full items-center gap-2">
                                {/* View Details Button */}
                                <Button 
                                    variant="outline" 
                                    size="sm"
                                    onClick={() => setViewDialogOpen(true)}
                                    className="flex-1 min-w-0 rounded-lg border-2 border-blue-200 hover:border-blue-300 hover:bg-blue-50 text-blue-700 font-medium transition-all duration-200"
                                >
                                    <Eye className="h-4 w-4" aria-hidden="true" />
                                    {language === 'vi' ? 'Xem chi tiết' : 'View Details'}
                                </Button>

                                {/* Actions Dropdown */}
                                <DropdownMenu>
                                    <DropdownMenuTrigger asChild>
                                        <Button
                                            variant="outline"
                                            size="sm"
                                            aria-label={language === 'vi' ? 'Thao tác khác' : 'More actions'}
                                            className="shrink-0 rounded-lg border-2 border-gray-200 hover:border-gray-300 hover:bg-gray-50 text-gray-700"
                                        >
                                            <MoreHorizontal className="h-4 w-4" aria-hidden="true" />
                                        </Button>
                                    </DropdownMenuTrigger>
                                    <DropdownMenuContent align="end" className="w-48">
                                        <DropdownMenuLabel>
                                            {language === 'vi' ? 'Thao tác' : 'Actions'}    
                                        </DropdownMenuLabel>
                                        <DropdownMenuSeparator />
                                        
                                        {/* Edit Action */}
                                        {canUpdateRoom && (
                                            <RoomFormAsDialog room={room} onUpdate={onUpdate}>
                                                <DropdownMenuItem onSelect={(e) => e.preventDefault()}>
                                                    <Edit className="h-4 w-4 mr-2" />
                                                    {language === 'vi' ? 'Chỉnh sửa' : 'Edit Room'}
                                                </DropdownMenuItem>
                                            </RoomFormAsDialog>
                                        )}

                                        <DropdownMenuItem
                                            onSelect={(event) => {
                                                event.preventDefault();
                                                setImagesOpen(true);
                                            }}
                                        >
                                            <Images className="h-4 w-4 mr-2" />
                                            {language === 'vi' ? 'Hình ảnh phòng' : 'Room images'}
                                        </DropdownMenuItem>

                                        {(canAnalyzePrice || canArchiveRoom) && <DropdownMenuSeparator />}

                                        {canAnalyzePrice && (
                                            <DropdownMenuItem
                                                onSelect={(event) => {
                                                    event.preventDefault();
                                                    setPriceRecommendationOpen(true);
                                                }}
                                            >
                                                <Sparkles className="mr-2 h-4 w-4 text-indigo-600" />
                                                {language === 'vi' ? 'AI đề xuất giá' : 'Price recommendation'}
                                            </DropdownMenuItem>
                                        )}

                                        {/* Delete Action */}
                                        {canArchiveRoom && (
                                            <DropdownMenuItem 
                                                onClick={() => setDeleteDialogOpen(true)}
                                                className="text-red-600 focus:text-red-600 focus:bg-red-50"
                                            >
                                                <Trash2 className="h-4 w-4 mr-2" />
                                                {language === 'vi' ? 'Xóa phòng' : 'Delete Room'}
                                            </DropdownMenuItem>
                                        )}
                                    </DropdownMenuContent>
                                </DropdownMenu>
                            </div>
                        </div>
                    </div>
                </CardContent>
            </Card>

            {/* View Details Dialog - Moved outside of Card */}
            <Dialog open={viewDialogOpen} onOpenChange={setViewDialogOpen}>
                <DialogContent className="min-w-4xl rounded-2xl border-0 shadow-2xl bg-gradient-to-br from-white via-slate-50/50 to-indigo-50/30 backdrop-blur-sm max-h-[85vh] overflow-y-auto">
                    <DialogHeader className="space-y-2 pb-4 border-b border-gray-100">
                        <DialogTitle className="flex items-center gap-3 text-xl font-bold text-gray-900">
                            <div className="p-2 bg-gradient-to-br from-indigo-500 to-purple-600 rounded-xl shadow-lg">
                                <Building className="h-5 w-5 text-white" />
                            </div>
                            {room.name}
                        </DialogTitle>
                        <DialogDescription className="text-sm text-gray-600 ml-10">
                            {language === 'vi' ? 'Thông tin chi tiết của phòng' : 'Detailed room information'}
                        </DialogDescription>
                    </DialogHeader>

                    <div className="space-y-6 py-6">
                        {/* Basic Information */}
                        <div className="bg-white rounded-xl p-6 border border-blue-100 shadow-sm">
                            <div className="flex items-center gap-2 mb-4">
                                <div className="w-3 h-3 rounded-full bg-gradient-to-r from-blue-500 to-indigo-500"></div>
                                <h4 className="font-bold text-lg text-gray-900">
                                    {language === 'vi' ? 'Thông tin cơ bản' : 'Basic Information'}
                                </h4>
                            </div>
                            <div className="grid grid-cols-2 gap-4">
                                <div className="bg-gradient-to-br from-blue-50 to-indigo-50 rounded-lg p-4 border border-blue-100">
                                    <div className="flex items-center gap-2 text-sm mb-2">
                                        <Building className="h-4 w-4 text-blue-600" />
                                        <span className="text-blue-600 font-medium">
                                            {language === 'vi' ? 'Mã phòng:' : 'Room ID:'}
                                        </span>
                                    </div>
                                    <span className="text-blue-800 font-bold text-lg">
                                        {room.room_id}
                                    </span>
                                </div>
                                
                                <div className="bg-gradient-to-br from-emerald-50 to-green-50 rounded-lg p-4 border border-emerald-100">
                                    <div className="flex items-center gap-2 text-sm mb-2">
                                        <Package className="h-4 w-4 text-emerald-600" />
                                        <span className="text-emerald-600 font-medium">
                                            {language === 'vi' ? 'Trạng thái:' : 'Status:'}
                                        </span>
                                    </div>
                                    <div className="mt-2">
                                        {getStatusBadge()}
                                    </div>
                                </div>
                            </div>
                        </div>

                        {/* Location & Type */}
                        <div className="bg-white rounded-xl p-6 border border-purple-100 shadow-sm">
                            <div className="flex items-center gap-2 mb-4">
                                <div className="w-3 h-3 rounded-full bg-gradient-to-r from-purple-500 to-pink-500"></div>
                                <h4 className="font-bold text-lg text-gray-900">
                                    {language === 'vi' ? 'Vị trí & Loại phòng' : 'Location & Room Type'}
                                </h4>
                            </div>
                            <div className="space-y-4">
                                {room.address && (
                                    <div className="bg-gradient-to-br from-purple-50 to-pink-50 rounded-lg p-4 border border-purple-100">
                                        <div className="flex items-center gap-2 text-sm mb-2">
                                            <MapPin className="h-4 w-4 text-purple-600" />
                                            <span className="text-purple-600 font-medium">
                                                {language === 'vi' ? 'Địa chỉ:' : 'Address:'}
                                            </span>
                                        </div>
                                        <span className="text-purple-800 font-bold text-lg">
                                            {room.address}
                                        </span>
                                    </div>
                                )}
                                
                                {room.typeOfRoom && (
                                    <div className="bg-gradient-to-br from-amber-50 to-orange-50 rounded-lg p-4 border border-amber-100">
                                        <div className="flex items-center gap-2 text-sm mb-2">
                                            <Package className="h-4 w-4 text-amber-600" />
                                            <span className="text-amber-600 font-medium">
                                                {language === 'vi' ? 'Loại phòng:' : 'Room Type:'}
                                            </span>
                                        </div>
                                        <span className="text-amber-800 font-bold text-lg">
                                            {translateRoomType(room.typeOfRoom)}
                                        </span>
                                    </div>
                                )}
                            </div>
                        </div>

                        {/* Dimensions & Pricing */}
                        <div className="bg-white rounded-xl p-6 border border-emerald-100 shadow-sm">
                            <div className="flex items-center gap-2 mb-4">
                                <div className="w-3 h-3 rounded-full bg-gradient-to-r from-emerald-500 to-green-500"></div>
                                <h4 className="font-bold text-lg text-gray-900">
                                    {language === 'vi' ? 'Kích thước & Giá cả' : 'Dimensions & Pricing'}
                                </h4>
                            </div>
                            <div className="grid grid-cols-3 gap-4">
                                <div className="bg-gradient-to-br from-cyan-50 to-blue-50 rounded-lg p-4 border border-cyan-100">
                                    <div className="flex items-center gap-2 text-sm mb-2">
                                        <Ruler className="h-4 w-4 text-cyan-600" />
                                        <span className="text-cyan-600 font-medium">
                                            {language === 'vi' ? 'Kích thước:' : 'Dimensions:'}
                                        </span>
                                    </div>
                                    <div className="space-y-1">
                                        <span className="text-cyan-800 font-bold text-lg block">
                                            {room.width}m × {room.height}m
                                        </span>
                                        <span className="text-cyan-600 text-sm">
                                            ({(room.width * room.height).toFixed(1)} m²)
                                        </span>
                                    </div>
                                </div>
                                
                                <div className="bg-gradient-to-br from-emerald-50 to-green-50 rounded-lg p-4 border border-emerald-100">
                                    <div className="flex items-center gap-2 text-sm mb-2">
                                        <DollarSign className="h-4 w-4 text-emerald-600" />
                                        <span className="text-emerald-600 font-medium">
                                            {language === 'vi' ? 'Giá thuê:' : 'Rent Price:'}
                                        </span>
                                    </div>
                                    <div className="space-y-1">
                                        <span className="text-emerald-800 font-bold text-lg block">
                                            {formatPrice(room.baseRent)} VND
                                        </span>
                                        <span className="text-emerald-600 text-sm">
                                            {language === 'vi' ? 'mỗi tháng' : 'per month'}
                                        </span>
                                    </div>
                                </div>

                                <div className="bg-gradient-to-br from-blue-50 to-indigo-50 rounded-lg p-4 border border-blue-100">
                                    <div className="flex items-center gap-2 text-sm mb-2">
                                        <Users className="h-4 w-4 text-blue-600" />
                                        <span className="text-blue-600 font-medium">
                                            {language === 'vi' ? 'Số người tối đa:' : 'Max Tenants:'}
                                        </span>
                                    </div>
                                    <div className="space-y-1">
                                        <span className="text-blue-800 font-bold text-lg block">
                                            {room.maxTenants || 4}
                                        </span>
                                        <span className="text-blue-600 text-sm">
                                            {language === 'vi' ? 'người' : 'people'}
                                        </span>
                                    </div>
                                </div>
                            </div>
                        </div>

                        {/* Thông tin chi tiết, tiện nghi, mô tả (V3) */}
                        <RoomDetailsView room={room} />

                        {/* Manager Information Section */}
                        <div className="bg-white rounded-xl p-6 border border-teal-100 shadow-sm">
                            <div className="flex items-center gap-2 mb-4">
                                <div className="w-3 h-3 rounded-full bg-gradient-to-r from-teal-500 to-cyan-500"></div>
                                <h4 className="font-bold text-lg text-gray-900">
                                    {language === 'vi' ? 'Thông tin người quản lý' : 'Manager Information'}
                                </h4>
                            </div>
                            <div className="grid grid-cols-2 gap-4">
                                <div className="bg-gradient-to-br from-teal-50 to-cyan-50 rounded-lg p-4 border border-teal-100">
                                    <div className="flex items-center gap-2 text-sm mb-2">
                                        <User className="h-4 w-4 text-teal-600" />
                                        <span className="text-teal-600 font-medium">
                                            {language === 'vi' ? 'Tên người quản lý:' : 'Manager Name:'}
                                        </span>
                                    </div>
                                    <span className="text-teal-800 font-bold text-lg">
                                        {getManagerInfo().name}
                                    </span>
                                </div>
                                
                                {getManagerInfo().id && (
                                    <div className="bg-gradient-to-br from-gray-50 to-slate-50 rounded-lg p-4 border border-gray-100">
                                        <div className="flex items-center gap-2 text-sm mb-2">
                                            <Package className="h-4 w-4 text-gray-500" />
                                            <span className="text-gray-500 font-medium">
                                                {language === 'vi' ? 'Mã quản lý:' : 'Manager ID:'}
                                            </span>
                                        </div>
                                        <span className="text-gray-700 font-bold text-lg">
                                            {getManagerInfo().id}
                                        </span>
                                    </div>
                                )}
                            </div>
                        </div>

                        {/* Room Items Section */}
                        {room.furnitures && room.furnitures.length > 0 && (
                            <div className="bg-white rounded-xl p-6 border border-orange-100 shadow-sm">
                                <div className="flex items-center gap-2 mb-4">
                                    <div className="w-3 h-3 rounded-full bg-gradient-to-r from-orange-500 to-red-500"></div>
                                    <h4 className="font-bold text-lg text-gray-900">
                                        {language === 'vi' ? 'Vật dụng trong phòng' : 'Room Items'}
                                    </h4>
                                </div>
                                <div className="bg-gradient-to-br from-orange-50 to-red-50 rounded-lg p-4 border border-orange-100">
                                    <span className="text-orange-800 font-medium">
                                        {Array.isArray(room.furnitures) ? room.furnitures.join(', ') : room.furnitures}
                                    </span>
                                </div>
                            </div>
                        )}
                    </div>

                    <DialogFooter className="border-t border-gray-100 pt-4">
                        <Button 
                            onClick={() => setViewDialogOpen(false)}
                            className="rounded-xl px-6 py-2 bg-gradient-to-r from-indigo-500 to-purple-500 hover:from-indigo-600 hover:to-purple-600 text-white font-semibold"
                        >
                            {language === 'vi' ? 'Đóng' : 'Close'}
                        </Button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>

            {/* Delete Dialog */}
            <Dialog open={deleteDialogOpen} onOpenChange={setDeleteDialogOpen}>
                <DialogContent className="sm:max-w-[425px]">
                    <DialogHeader>
                        <DialogTitle className="flex items-center gap-2 text-red-600">
                            <Trash2 className="h-5 w-5" />
                            {language === 'vi' ? 'Xác nhận xóa' : 'Confirm Deletion'}
                        </DialogTitle>
                        <DialogDescription className="text-gray-600">
                            {language === 'vi' 
                                ? `Bạn có chắc chắn muốn xóa phòng "${room.name}" khỏi danh sách? Lịch sử hợp đồng và hóa đơn sẽ được giữ lại.`
                                : `Are you sure you want to remove room "${room.name}" from the list? Contract and invoice history will be preserved.`
                            }
                        </DialogDescription>
                    </DialogHeader>
                    <DialogFooter className="gap-2">
                        <Button 
                            variant="outline"
                            onClick={() => setDeleteDialogOpen(false)}
                            disabled={isDeleting}
                        >
                            {language === 'vi' ? 'Hủy' : 'Cancel'}
                        </Button>
                        <Button 
                            variant="destructive" 
                            disabled={isDeleting}
                            className="min-w-20"
                            onClick={async () => {
                                if (!room.room_id) {
                                    showError(language === 'vi' ? 'Không thể xóa: Thiếu ID phòng' : 'Cannot delete: Missing room ID');
                                    return;
                                }
                                
                                try {
                                    setIsDeleting(true);
                                    console.log('Attempting to delete room with ID:', room.room_id);
                                    
                                    const result = await deleteRoom(room.room_id);
                                    console.log('Delete result:', result);
                                    
                                    if (result.success) {
                                        showSuccess(
                                            language === 'vi' 
                                                ? 'Xóa phòng thành công!' 
                                                : 'Room deleted successfully!'
                                        );
                                        setDeleteDialogOpen(false);
                                        onDelete?.();
                                    } else {
                                        // Handle API error response
                                        const errorText = result.error || (language === 'vi' ? 'Xóa thất bại' : 'Delete failed');
                                        
                                        let errorMessage = language === 'vi' 
                                            ? 'Có lỗi xảy ra khi xóa phòng. Vui lòng thử lại.' 
                                            : 'An error occurred while deleting the room. Please try again.';
                                            
                                        console.log('Error from API:', errorText);
                                        
                                        // Check for specific validation error messages from backend
                                        if (errorText.includes("đang được thuê") || errorText.includes("hoatDong") || errorText.includes("trang thái hiện tại: hoatDong")) {
                                            errorMessage = language === 'vi'
                                                ? "Không thể xóa phòng vì phòng đang được thuê. Chỉ có thể xóa phòng khi phòng ở trạng thái 'Phòng trống'."
                                                : "Cannot delete room because it's currently rented. Can only delete rooms when they are 'Available'.";
                                        } else if (errorText.includes("bảo trì") || errorText.includes("baoTri")) {
                                            errorMessage = language === 'vi'
                                                ? "Không thể xóa phòng vì phòng đang trong tình trạng bảo trì."
                                                : "Cannot delete room because it's under maintenance.";
                                        } else if (errorText.includes("đã bị xóa") || errorText.includes("daXoa")) {
                                            errorMessage = language === 'vi'
                                                ? "Phòng này đã được xóa trước đó."
                                                : "This room has already been deleted.";
                                        } else if (errorText && errorText.trim() !== '' && errorText !== 'Failed to delete room') {
                                            // Use the actual backend error message if it's meaningful and in Vietnamese
                                            if (errorText.includes("Không thể xóa phòng")) {
                                                errorMessage = errorText; // Use the exact backend message
                                            } else {
                                                errorMessage = errorText;
                                            }
                                        }
                                        
                                        console.log('Final error message to show:', errorMessage);
                                        
                                        // Force close the delete dialog first
                                        setDeleteDialogOpen(false);
                                        
                                        // Show error toast with a slight delay to ensure dialog is closed
                                        setTimeout(() => {
                                            showError(errorMessage);
                                            console.log('Error toast triggered');
                                        }, 100);
                                    }
                                } catch (error: unknown) {
                                    console.error('Unexpected error:', error);
                                    // Fallback error handling for any unexpected errors
                                    setDeleteDialogOpen(false);
                                    setTimeout(() => {
                                        showError(language === 'vi' 
                                            ? 'Có lỗi không mong muốn xảy ra. Vui lòng thử lại.' 
                                            : 'An unexpected error occurred. Please try again.');
                                    }, 100);
                                } finally {
                                    setIsDeleting(false);
                                }
                            }}
                        >
                            {isDeleting 
                                ? (language === 'vi' ? 'Đang xóa...' : 'Deleting...') 
                                : (language === 'vi' ? 'Xóa' : 'Delete')
                            }
                        </Button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>
            
            <RoomImagesDialog
                roomId={room.room_id}
                roomName={room.name}
                open={imagesOpen}
                onOpenChange={setImagesOpen}
                onChanged={onUpdate}
                onError={showError}
                onSuccess={showSuccess}
            />

            {canAnalyzePrice && (
                <RoomPriceRecommendationDialog
                    room={room}
                    open={priceRecommendationOpen}
                    onOpenChange={setPriceRecommendationOpen}
                    onApplied={() => {
                        onUpdate?.();
                        showSuccess(
                            language === 'vi'
                                ? 'Đã cập nhật giá cơ bản cho hợp đồng mới.'
                                : 'Base rent updated for new contracts.',
                        );
                    }}
                />
            )}

            {/* Toast Component */}
            {toast && (
                <Toast
                    key={toast.id}
                    message={toast.message}
                    type={toast.type}
                    duration={toast.duration}
                    onClose={removeToast}
                />
            )}
        </>
    );
}