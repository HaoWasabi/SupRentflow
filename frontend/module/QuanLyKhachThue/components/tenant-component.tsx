"use client"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardHeader} from "@/components/ui/card"
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu"
import { useLanguageStore } from "@/zustand/language-tranlator"
import { useTaiKhoanStore } from "@/zustand/taikhoan-store"
import {  Edit, Trash2, Phone, User, Calendar, MapPin, CreditCard, RotateCcw, MoreHorizontal, Eye, PhoneCall, PhoneOff, Loader2 } from "lucide-react"
import { TenantFormEditing } from "./tenant-form-editing"
import { deleteTenant, restoreTenant, makePhoneCall, getCallStatus, terminateCall } from "../api/api-tenant"
import { useState, useEffect, useCallback } from "react"
import { Tenant } from "../types/Tenant"
import { useToast } from "@/hook/useToast"
import { Toast } from "@/components/toast"
import { useCan, useIsOwner } from "@/zustand/permission-store"

interface TenantComponentProps {
    tenant: Tenant;
    onUpdate?: () => void;
    onDelete?: () => void;
}

/** Lấy chữ cái đầu của tên đệm cuối và tên (VD: "Trịnh Văn Khoa" -> "VK"). */
function getInitials(name?: string) {
    const parts = (name ?? '').trim().split(/\s+/).filter(Boolean);
    if (parts.length === 0) return '?';
    if (parts.length === 1) return parts[0].charAt(0).toUpperCase();
    return (parts[parts.length - 2].charAt(0) + parts[parts.length - 1].charAt(0)).toUpperCase();
}

export default function TenantComponent({ tenant, onUpdate, onDelete }: TenantComponentProps) {

    const { language } = useLanguageStore();
    const { taiKhoan } = useTaiKhoanStore();
    const [isDeleting, setIsDeleting] = useState(false);
    const [isRestoring, setIsRestoring] = useState(false);
    const [deleteDialogOpen, setDeleteDialogOpen] = useState(false);
    const [restoreDialogOpen, setRestoreDialogOpen] = useState(false);
    const [seeDialogOpen, setSeeDialogOpen] = useState(false);
    
    // Phone call state management
    const [phoneCallDialogOpen, setPhoneCallDialogOpen] = useState(false);
    const [isInitiatingCall, setIsInitiatingCall] = useState(false);
    const [currentCall, setCurrentCall] = useState<{
        callId: string;
        status: 'initiated' | 'ringing' | 'in-progress' | 'completed' | 'failed' | 'busy' | 'no-answer';
        startTime: Date;
        duration?: number;
    } | null>(null);
    const [callStatusPollingInterval, setCallStatusPollingInterval] = useState<NodeJS.Timeout | null>(null);
    
    const { toast, showSuccess, showError, removeToast } = useToast();

    // Quyền theo src/rbac/policy.rs: sửa = tenants.update, xóa/khôi phục = tenants.archive, gọi Twilio = chủ sở hữu.
    const canUpdate = useCan('tenants.update');
    const canArchive = useCan('tenants.archive');
    const canCall = useIsOwner() && !!tenant.dienThoai && tenant.trangThai === 'hoatDong';
    const hasActions = canUpdate || canArchive || canCall;

    // Helper function to get manager name
    const getManagerName = () => {
        // In a SAAS system, if the tenant belongs to the current manager,
        // we can get the name from the current user context
        if (tenant.maNguoiQuanLy && taiKhoan) {
            if (tenant.maNguoiQuanLy === taiKhoan.maTaiKhoan) {
                return taiKhoan.hoTen || 'Unknown Manager';
            }
        }
        return 'Unknown Manager';
    };

    // Helper function to get status badge
    const getStatusBadge = () => {
        const statusConfig = {
            'hoatDong': {
                variant: 'default' as const,
                className: 'bg-gradient-to-r from-emerald-500 to-green-500 text-white border-0 px-2.5 py-1 text-xs font-semibold whitespace-nowrap shadow-sm',
                text: language === 'vi' ? 'Đang hoạt động' : 'Active',
                icon: <div className="w-2 h-2 rounded-full bg-white/80 mr-1"></div>
            },
            'daXoa': {
                variant: 'destructive' as const,
                className: 'bg-gradient-to-r from-red-500 to-rose-500 text-white border-0 px-2.5 py-1 text-xs font-semibold whitespace-nowrap shadow-sm',
                text: language === 'vi' ? 'Đã xóa' : 'Deleted',
                icon: <div className="w-2 h-2 rounded-full bg-white/60 mr-1"></div>
            }
        };

        const config = statusConfig[tenant.trangThai as keyof typeof statusConfig];
        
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

        // Fallback for any unexpected values (should not happen based on your data)
        return (
            <Badge variant="outline" className="bg-gradient-to-r from-gray-400 to-slate-500 text-white border-0 px-3 py-1 text-xs font-semibold">
                {tenant.trangThai || (language === 'vi' ? 'Không xác định' : 'Unknown')}
            </Badge>
        );
    };

    // Phone call handler functions
    const handleMakePhoneCall = useCallback(async () => {
        if (!tenant.dienThoai) {
            showError(language === 'vi' ? 'Số điện thoại không khả dụng' : 'Phone number not available');
            return;
        }

        setIsInitiatingCall(true);
        try {
            const result = await makePhoneCall(tenant.dienThoai);
            
            if (result.success && result.data?.callId) {
                setCurrentCall({
                    callId: result.data.callId,
                    status: result.data.callStatus || 'initiated',
                    startTime: new Date()
                });
                setPhoneCallDialogOpen(true);
                showSuccess(language === 'vi' ? 'Cuộc gọi đã được khởi tạo' : 'Phone call initiated');
                
                // Start polling for call status
                startCallStatusPolling(result.data.callId);
            } else {
                showError(result.message || (language === 'vi' ? 'Không thể thực hiện cuộc gọi' : 'Failed to make phone call'));
            }
        } catch (error) {
            console.error('Error making phone call:', error);
            showError(language === 'vi' ? 'Có lỗi xảy ra khi thực hiện cuộc gọi' : 'An error occurred while making the phone call');
        } finally {
            setIsInitiatingCall(false);
        }
    }, [tenant.dienThoai, language, showSuccess, showError]);

    const startCallStatusPolling = useCallback((callId: string) => {
        const interval = setInterval(async () => {
            try {
                const statusResult = await getCallStatus(callId);
                if (statusResult.success && statusResult.data) {
                    setCurrentCall(prev => prev ? {
                        ...prev,
                        status: statusResult.data!.status,
                        duration: statusResult.data!.duration
                    } : null);

                    // Stop polling if call is completed or failed
                    if (['completed', 'failed', 'busy', 'no-answer'].includes(statusResult.data.status)) {
                        clearInterval(interval);
                        setCallStatusPollingInterval(null);
                        
                        // Show final status message
                        const statusMessages = {
                            'completed': language === 'vi' ? 'Cuộc gọi đã hoàn thành' : 'Call completed',
                            'failed': language === 'vi' ? 'Cuộc gọi thất bại' : 'Call failed',
                            'busy': language === 'vi' ? 'Máy bận' : 'Line busy',
                            'no-answer': language === 'vi' ? 'Không trả lời' : 'No answer'
                        };
                        
                        showSuccess(statusMessages[statusResult.data.status as keyof typeof statusMessages]);
                    }
                }
            } catch (error) {
                console.error('Error polling call status:', error);
            }
        }, 2000); // Poll every 2 seconds

        setCallStatusPollingInterval(interval);
    }, [language, showSuccess]);

    const handleTerminateCall = useCallback(async () => {
        if (!currentCall?.callId) return;

        try {
            const result = await terminateCall(currentCall.callId);
            if (result.success) {
                setCurrentCall(prev => prev ? { ...prev, status: 'completed' } : null);
                showSuccess(language === 'vi' ? 'Cuộc gọi đã được kết thúc' : 'Call terminated');
                
                // Stop polling
                if (callStatusPollingInterval) {
                    clearInterval(callStatusPollingInterval);
                    setCallStatusPollingInterval(null);
                }
                
                // Close dialog after a short delay
                setTimeout(() => {
                    setPhoneCallDialogOpen(false);
                    setCurrentCall(null);
                }, 1500);
            } else {
                showError(result.message || (language === 'vi' ? 'Không thể kết thúc cuộc gọi' : 'Failed to terminate call'));
            }
        } catch (error) {
            console.error('Error terminating call:', error);
            showError(language === 'vi' ? 'Có lỗi xảy ra khi kết thúc cuộc gọi' : 'An error occurred while terminating the call');
        }
    }, [currentCall?.callId, callStatusPollingInterval, language, showSuccess, showError]);

    // Cleanup polling interval on unmount
    useEffect(() => {
        return () => {
            if (callStatusPollingInterval) {
                clearInterval(callStatusPollingInterval);
            }
        };
    }, [callStatusPollingInterval]);

    // Helper function to get call status display
    const getCallStatusDisplay = () => {
        if (!currentCall) return { text: '', color: 'gray' };

        const statusMap = {
            'initiated': { 
                text: language === 'vi' ? 'Đang khởi tạo...' : 'Initiating...', 
                color: 'blue' 
            },
            'ringing': { 
                text: language === 'vi' ? 'Đang đổ chuông...' : 'Ringing...', 
                color: 'yellow' 
            },
            'in-progress': { 
                text: language === 'vi' ? 'Đang đàm thoại' : 'In Progress', 
                color: 'green' 
            },
            'completed': { 
                text: language === 'vi' ? 'Đã hoàn thành' : 'Completed', 
                color: 'green' 
            },
            'failed': { 
                text: language === 'vi' ? 'Thất bại' : 'Failed', 
                color: 'red' 
            },
            'busy': { 
                text: language === 'vi' ? 'Máy bận' : 'Busy', 
                color: 'red' 
            },
            'no-answer': { 
                text: language === 'vi' ? 'Không trả lời' : 'No Answer', 
                color: 'orange' 
            }
        };

        return statusMap[currentCall.status] || { text: currentCall.status, color: 'gray' };
    };

    return (
        <>
            <Card className="flex h-full w-full min-w-0 flex-col border-0 rounded-2xl bg-gradient-to-br from-white via-slate-50 to-blue-50/30 transition-shadow duration-300 hover:shadow-xl">
                <CardHeader className="pb-3">
                    <div className="flex items-start gap-3">
                        <div
                            className="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-gradient-to-br from-blue-500 to-indigo-600 text-sm font-bold text-white shadow-md"
                            aria-hidden="true"
                        >
                            {getInitials(tenant.hoTen)}
                        </div>
                        <div className="min-w-0 flex-1">
                            <h3 className="line-clamp-2 break-words text-lg font-bold leading-tight text-gray-900" title={tenant.hoTen}>
                                {tenant.hoTen}
                            </h3>
                            <p className="mt-0.5 text-xs text-gray-600">
                                {language === 'vi' ? 'Mã khách' : 'Tenant ID'}: #{tenant.maKhach}
                            </p>
                        </div>
                        <div className="shrink-0">
                            {getStatusBadge()}
                        </div>
                    </div>
                </CardHeader>

                <CardContent className="flex flex-1 flex-col gap-4 pt-0">
                    {/* Thông tin chính: mỗi dòng một trường để số dài không bị cắt */}
                    <dl className="space-y-2 rounded-xl border border-blue-100 bg-white p-3 text-sm shadow-sm">
                        <div className="flex items-center gap-3">
                            <dt className="flex w-24 shrink-0 items-center gap-2 text-gray-600">
                                <CreditCard className="h-4 w-4 text-blue-600" aria-hidden="true" />
                                CCCD
                            </dt>
                            <dd className="min-w-0 truncate font-semibold tabular-nums text-gray-900">
                                {tenant.maCanCuoc || '—'}
                            </dd>
                        </div>
                        <div className="flex items-center gap-3">
                            <dt className="flex w-24 shrink-0 items-center gap-2 text-gray-600">
                                <Phone className="h-4 w-4 text-purple-600" aria-hidden="true" />
                                {language === 'vi' ? 'Điện thoại' : 'Phone'}
                            </dt>
                            <dd className="min-w-0 truncate font-semibold tabular-nums">
                                {tenant.dienThoai
                                    ? <a href={`tel:${tenant.dienThoai}`} className="text-gray-900 hover:text-blue-700 hover:underline">{tenant.dienThoai}</a>
                                    : <span className="text-gray-900">—</span>}
                            </dd>
                        </div>
                        <div className="flex items-start gap-3">
                            <dt className="flex w-24 shrink-0 items-center gap-2 text-gray-600">
                                <MapPin className="h-4 w-4 text-emerald-600" aria-hidden="true" />
                                {language === 'vi' ? 'Địa chỉ' : 'Address'}
                            </dt>
                            <dd className="min-w-0 line-clamp-2 break-words text-gray-900" title={tenant.thuongTru}>
                                {tenant.thuongTru || '—'}
                            </dd>
                        </div>
                    </dl>

                    {/* Action Buttons */}
                    <div className="mt-auto">
                        <div className="flex items-center gap-2">
                            <div className="flex w-full items-center gap-2">
                                {/* See Tenant Button */}
                                <Button 
                                    variant="outline" 
                                    size="sm"
                                    onClick={() => setSeeDialogOpen(true)}
                                    className="flex-1 min-w-0 rounded-lg border-2 border-emerald-200 hover:border-emerald-300 hover:bg-emerald-50 text-emerald-700 font-medium transition-all duration-200"
                                >
                                    <Eye className="h-4 w-4" aria-hidden="true" />
                                    {language === 'vi' ? 'Xem chi tiết' : 'See Details'}
                                </Button>

                                {/* Actions Dropdown */}
                                {hasActions && (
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
                                    <DropdownMenuContent align="end" className="w-56">
                                        {canUpdate && (
                                        <TenantFormEditing tenant={tenant} onUpdate={onUpdate}>
                                            <DropdownMenuItem onSelect={(e) => e.preventDefault()}>
                                                <Edit className="h-4 w-4 mr-2" />
                                                {language === 'vi' ? 'Chỉnh sửa' : 'Edit'}
                                            </DropdownMenuItem>
                                        </TenantFormEditing>
                                        )}
                                        
                                        {canCall && (
                                            <DropdownMenuItem 
                                                onClick={handleMakePhoneCall}
                                                disabled={isInitiatingCall || currentCall !== null}
                                                className="flex items-center gap-2 cursor-pointer"
                                            >
                                                {isInitiatingCall ? (
                                                    <Loader2 className="h-4 w-4 animate-spin" />
                                                ) : (
                                                    <PhoneCall className="h-4 w-4" />
                                                )}
                                                {isInitiatingCall 
                                                    ? (language === 'vi' ? 'Đang gọi...' : 'Calling...') 
                                                    : (language === 'vi' ? 'Gọi điện Twilio' : 'Call via Twilio')
                                                }
                                            </DropdownMenuItem>
                                        )}
                                        
                                        {canArchive && (tenant.trangThai === 'hoatDong' ? (
                                            <DropdownMenuItem 
                                                onClick={() => setDeleteDialogOpen(true)}
                                                className="flex items-center gap-2 cursor-pointer text-red-600 focus:text-red-600"
                                            >
                                                <Trash2 className="h-4 w-4" />
                                                {language === 'vi' ? 'Xóa khách thuê' : 'Delete Tenant'}
                                            </DropdownMenuItem>
                                        ) : (
                                            <DropdownMenuItem 
                                                onClick={() => setRestoreDialogOpen(true)}
                                                className="flex items-center gap-2 cursor-pointer text-green-600 focus:text-green-600"
                                            >
                                                <RotateCcw className="h-4 w-4" />
                                                {language === 'vi' ? 'Khôi phục' : 'Restore'}
                                            </DropdownMenuItem>
                                        ))}
                                    </DropdownMenuContent>
                                </DropdownMenu>
                                )}
                            </div>
                        </div>
                    </div>
                </CardContent>
            </Card>

            {/* Delete Dialog */}
            {tenant.trangThai === 'hoatDong' && (
                <Dialog open={deleteDialogOpen} onOpenChange={setDeleteDialogOpen}>
                    <DialogContent className="sm:max-w-[425px]">
                        <DialogHeader>
                            <DialogTitle className="flex items-center gap-2 text-red-600">
                                <Trash2 className="h-5 w-5" />
                                {language === 'vi' ? 'Xác nhận xóa' : 'Confirm Deletion'}
                            </DialogTitle>
                            <DialogDescription className="text-gray-600">
                                {language === 'vi' 
                                    ? `Bạn có chắc chắn muốn xóa khách thuê "${tenant.hoTen}"? Khách thuê sẽ được đánh dấu là đã xóa nhưng dữ liệu vẫn được lưu trữ.`
                                    : `Are you sure you want to delete tenant "${tenant.hoTen}"? The tenant will be marked as deleted but data will be preserved.`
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
                                    if (!tenant.maKhach) {
                                        showError(language === 'vi' ? 'Không thể xóa: Thiếu ID khách thuê' : 'Cannot delete: Missing tenant ID');
                                        return;
                                    }
                                    
                                    try {
                                        setIsDeleting(true);
                                        console.log('Attempting to delete tenant with ID:', tenant.maKhach);
                                        
                                        const result = await deleteTenant(tenant.maKhach);
                                        console.log('Delete result:', result);
                                        
                                        // Check if response contains an error
                                        if ('error' in result) {
                                            // Handle API error response
                                            let errorMessage = language === 'vi' 
                                                ? 'Có lỗi xảy ra khi xóa khách thuê. Vui lòng thử lại.' 
                                                : 'An error occurred while deleting the tenant. Please try again.';
                                                
                                            // Check for specific validation error messages from backend
                                            if (result.error.includes("đang có hợp đồng hoạt động") || result.error.includes("active contract")) {
                                                errorMessage = language === 'vi'
                                                    ? "Không thể xóa khách thuê vì đang có hợp đồng hoạt động. Vui lòng kết thúc hợp đồng trước khi xóa."
                                                    : "Cannot delete tenant because they have active contracts. Please terminate the contract before deleting.";
                                            } else if (result.error && result.error.trim() !== '' && result.error !== 'Failed to delete tenant') {
                                                errorMessage = result.error;
                                            }
                                            
                                            showError(errorMessage);
                                        } else if (result.success || (result.status && result.status >= 200 && result.status < 300)) {
                                            showSuccess(
                                                language === 'vi' 
                                                    ? 'Xóa khách thuê thành công!' 
                                                    : 'Tenant deleted successfully!'
                                            );
                                            setDeleteDialogOpen(false);
                                            onDelete?.();
                                        } else {
                                            showError(result.message || (language === 'vi' ? 'Xóa thất bại' : 'Delete failed'));
                                        }
                                    } catch (error: any) {
                                        console.error('Unexpected error:', error);
                                        // Fallback error handling for any unexpected errors
                                        showError(language === 'vi' 
                                            ? 'Có lỗi không mong muốn xảy ra. Vui lòng thử lại.' 
                                            : 'An unexpected error occurred. Please try again.');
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
            )}

            {/* Restore Dialog */}
            {tenant.trangThai === 'daXoa' && (
                <Dialog open={restoreDialogOpen} onOpenChange={setRestoreDialogOpen}>
                    <DialogContent className="sm:max-w-[425px]">
                        <DialogHeader>
                            <DialogTitle className="flex items-center gap-2 text-green-600">
                                <RotateCcw className="h-5 w-5" />
                                {language === 'vi' ? 'Xác nhận khôi phục' : 'Confirm Restoration'}
                            </DialogTitle>
                            <DialogDescription className="text-gray-600">
                                {language === 'vi' 
                                    ? `Bạn có chắc chắn muốn khôi phục khách thuê "${tenant.hoTen}"? Khách thuê sẽ trở lại trạng thái hoạt động.`
                                    : `Are you sure you want to restore tenant "${tenant.hoTen}"? The tenant will be returned to active status.`
                                }
                            </DialogDescription>
                        </DialogHeader>
                        <DialogFooter className="gap-2">
                            <Button 
                                variant="outline"
                                onClick={() => setRestoreDialogOpen(false)}
                                disabled={isRestoring}
                            >
                                {language === 'vi' ? 'Hủy' : 'Cancel'}
                            </Button>
                            <Button 
                                variant="default" 
                                disabled={isRestoring}
                                className="min-w-20 bg-green-600 hover:bg-green-700"
                                onClick={async () => {
                                    if (!tenant.maKhach) {
                                        showError(language === 'vi' ? 'Không thể khôi phục: Thiếu ID khách thuê' : 'Cannot restore: Missing tenant ID');
                                        return;
                                    }
                                    
                                    try {
                                        setIsRestoring(true);
                                        console.log('Attempting to restore tenant with ID:', tenant.maKhach);
                                        
                                        const result = await restoreTenant(tenant.maKhach);
                                        console.log('Restore result:', result);
                                        
                                        if (result.success || (result.status && result.status >= 200 && result.status < 300)) {
                                            showSuccess(
                                                language === 'vi' 
                                                    ? 'Khôi phục khách thuê thành công!' 
                                                    : 'Tenant restored successfully!'
                                            );
                                            setRestoreDialogOpen(false);
                                            onUpdate?.(); // Refresh the list to show updated status
                                        } else {
                                            showError(result.message || (language === 'vi' ? 'Khôi phục thất bại' : 'Restore failed'));
                                        }
                                    } catch (error) {
                                        console.error('Error restoring tenant:', error);
                                        showError(
                                            language === 'vi' 
                                                ? 'Có lỗi xảy ra khi khôi phục khách thuê. Vui lòng thử lại.' 
                                                : 'An error occurred while restoring the tenant. Please try again.'
                                        );
                                    } finally {
                                        setIsRestoring(false);
                                    }
                                }}
                            >
                                {isRestoring 
                                    ? (language === 'vi' ? 'Đang khôi phục...' : 'Restoring...') 
                                    : (language === 'vi' ? 'Khôi phục' : 'Restore')
                                }
                            </Button>
                        </DialogFooter>
                    </DialogContent>
                </Dialog>
            )}

            {/* See Tenant Details Dialog */}
            <Dialog open={seeDialogOpen} onOpenChange={setSeeDialogOpen}>
                <DialogContent className="max-w-4xl rounded-2xl border-0 shadow-2xl bg-gradient-to-br from-white via-slate-50/50 to-blue-50/30 backdrop-blur-sm max-h-[85vh] overflow-y-auto">
                    <DialogHeader className="space-y-2 pb-4 border-b border-gray-100">
                        <DialogTitle className="flex items-center gap-3 text-xl font-bold text-gray-900">
                            <div className="p-2 bg-gradient-to-br from-blue-500 to-indigo-600 rounded-xl shadow-lg">
                                <User className="h-5 w-5 text-white" />
                            </div>
                            {tenant.hoTen}
                        </DialogTitle>
                        <DialogDescription className="text-sm text-gray-600 ml-10">
                            {language === 'vi' ? 'Thông tin chi tiết của khách thuê' : 'Detailed tenant information'}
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
                                
                                <div className="bg-gradient-to-br from-emerald-50 to-green-50 rounded-lg p-4 border border-emerald-100">
                                    <div className="flex items-center gap-2 text-sm mb-2">
                                        <Calendar className="h-4 w-4 text-emerald-600" />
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

                        {/* Personal Details */}
                        <div className="bg-white rounded-xl p-6 border border-purple-100 shadow-sm">
                            <div className="flex items-center gap-2 mb-4">
                                <div className="w-3 h-3 rounded-full bg-gradient-to-r from-purple-500 to-pink-500"></div>
                                <h4 className="font-bold text-lg text-gray-900">
                                    {language === 'vi' ? 'Thông tin cá nhân' : 'Personal Information'}
                                </h4>
                            </div>
                            <div className="space-y-4">
                                {tenant.maCanCuoc && (
                                    <div className="bg-gradient-to-br from-blue-50 to-indigo-50 rounded-lg p-4 border border-blue-100">
                                        <div className="flex items-center gap-2 text-sm mb-2">
                                            <CreditCard className="h-4 w-4 text-blue-600" />
                                            <span className="text-blue-600 font-medium">
                                                {language === 'vi' ? 'Căn cước công dân:' : 'ID Card Number:'}
                                            </span>
                                        </div>
                                        <span className="text-blue-800 font-bold text-lg">
                                            {tenant.maCanCuoc}
                                        </span>
                                    </div>
                                )}
                                
                                {tenant.ngaySinh && (
                                    <div className="bg-gradient-to-br from-emerald-50 to-green-50 rounded-lg p-4 border border-emerald-100">
                                        <div className="flex items-center gap-2 text-sm mb-2">
                                            <Calendar className="h-4 w-4 text-emerald-600" />
                                            <span className="text-emerald-600 font-medium">
                                                {language === 'vi' ? 'Ngày sinh:' : 'Date of Birth:'}
                                            </span>
                                        </div>
                                        <span className="text-emerald-800 font-bold text-lg">
                                            {new Date(tenant.ngaySinh).toLocaleDateString(
                                                language === 'vi' ? 'vi-VN' : 'en-US'
                                            )}
                                        </span>
                                    </div>
                                )}
                            </div>
                        </div>

                        {/* Contact Information */}
                        <div className="bg-white rounded-xl p-6 border border-amber-100 shadow-sm">
                            <div className="flex items-center gap-2 mb-4">
                                <div className="w-3 h-3 rounded-full bg-gradient-to-r from-amber-500 to-orange-500"></div>
                                <h4 className="font-bold text-lg text-gray-900">
                                    {language === 'vi' ? 'Thông tin liên hệ' : 'Contact Information'}
                                </h4>
                            </div>
                            <div className="space-y-4">
                                {tenant.dienThoai && (
                                    <div className="bg-gradient-to-br from-purple-50 to-pink-50 rounded-lg p-4 border border-purple-100">
                                        <div className="flex items-center gap-2 text-sm mb-2">
                                            <Phone className="h-4 w-4 text-purple-600" />
                                            <span className="text-purple-600 font-medium">
                                                {language === 'vi' ? 'Số điện thoại:' : 'Phone Number:'}
                                            </span>
                                        </div>
                                        <span className="text-purple-800 font-bold text-lg">
                                            {tenant.dienThoai}
                                        </span>
                                    </div>
                                )}

                                {tenant.email && (
                                    <div className="bg-gradient-to-br from-blue-50 to-cyan-50 rounded-lg p-4 border border-blue-100">
                                        <div className="flex items-center gap-2 text-sm mb-2">
                                            <span className="h-4 w-4 text-blue-600">📧</span>
                                            <span className="text-blue-600 font-medium">
                                                {language === 'vi' ? 'Email:' : 'Email:'}
                                            </span>
                                        </div>
                                        <span className="text-blue-800 font-bold text-lg">
                                            {tenant.email}
                                        </span>
                                    </div>
                                )}
                                
                                {tenant.thuongTru && (
                                    <div className="bg-gradient-to-br from-amber-50 to-orange-50 rounded-lg p-4 border border-amber-100">
                                        <div className="flex items-center gap-2 text-sm mb-2">
                                            <MapPin className="h-4 w-4 text-amber-600" />
                                            <span className="text-amber-600 font-medium">
                                                {language === 'vi' ? 'Địa chỉ thường trú:' : 'Permanent Address:'}
                                            </span>
                                        </div>
                                        <span className="text-amber-800 font-bold text-lg">
                                            {tenant.thuongTru}
                                        </span>
                                    </div>
                                )}
                            </div>
                        </div>

                        {/* Manager Information Section - SAAS Support */}
                        {tenant.maNguoiQuanLy && (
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
                                            {getManagerName()}
                                        </span>
                                    </div>
                                    
                                    <div className="bg-gradient-to-br from-gray-50 to-slate-50 rounded-lg p-4 border border-gray-100">
                                        <div className="flex items-center gap-2 text-sm mb-2">
                                            <CreditCard className="h-4 w-4 text-gray-500" />
                                            <span className="text-gray-500 font-medium">
                                                {language === 'vi' ? 'Mã quản lý:' : 'Manager ID:'}
                                            </span>
                                        </div>
                                        <span className="text-gray-700 font-bold text-lg">
                                            {tenant.maNguoiQuanLy}
                                        </span>
                                    </div>
                                </div>
                            </div>
                        )}
                    </div>

                    <DialogFooter className="border-t border-gray-100 pt-4">
                        <Button 
                            onClick={() => setSeeDialogOpen(false)}
                            className="rounded-xl px-6 py-2 bg-gradient-to-r from-blue-500 to-indigo-500 hover:from-blue-600 hover:to-indigo-600 text-white font-semibold"
                        >
                            {language === 'vi' ? 'Đóng' : 'Close'}
                        </Button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>

            {/* Phone Call Dialog */}
            <Dialog open={phoneCallDialogOpen} onOpenChange={(open) => {
                if (!open && currentCall && ['completed', 'failed', 'busy', 'no-answer'].includes(currentCall.status)) {
                    setPhoneCallDialogOpen(false);
                    setCurrentCall(null);
                    if (callStatusPollingInterval) {
                        clearInterval(callStatusPollingInterval);
                        setCallStatusPollingInterval(null);
                    }
                }
            }}>
                <DialogContent className="sm:max-w-[500px] rounded-2xl border-0 shadow-2xl bg-gradient-to-br from-white via-slate-50 to-blue-50/30 backdrop-blur-sm">
                    <DialogHeader>
                        <DialogTitle className="flex items-center gap-3 text-xl font-bold text-gray-900">
                            <div className="p-3 bg-gradient-to-br from-green-500 to-emerald-600 rounded-xl shadow-lg">
                                <PhoneCall className="h-6 w-6 text-white" />
                            </div>
                            {language === 'vi' ? 'Cuộc gọi đang diễn ra' : 'Ongoing Call'}
                        </DialogTitle>
                        <DialogDescription className="text-gray-600 ml-12">
                            {language === 'vi' ? `Đang gọi cho ${tenant.hoTen}` : `Calling ${tenant.hoTen}`}
                        </DialogDescription>
                    </DialogHeader>

                    <div className="space-y-6 py-6">
                        {/* Call Information */}
                        <div className="bg-white rounded-xl p-6 border border-blue-100 shadow-sm">
                            <div className="flex items-center gap-3 mb-4">
                                <div className="w-3 h-3 rounded-full bg-gradient-to-r from-blue-500 to-indigo-500"></div>
                                <h4 className="font-bold text-lg text-gray-900">
                                    {language === 'vi' ? 'Thông tin cuộc gọi' : 'Call Information'}
                                </h4>
                            </div>
                            
                            <div className="space-y-4">
                                {/* Phone Number */}
                                <div className="flex items-center justify-between p-3 bg-gradient-to-br from-purple-50 to-pink-50 rounded-lg border border-purple-100">
                                    <div className="flex items-center gap-2">
                                        <Phone className="h-4 w-4 text-purple-600" />
                                        <span className="text-purple-600 font-medium">
                                            {language === 'vi' ? 'Số điện thoại:' : 'Phone Number:'}
                                        </span>
                                    </div>
                                    <span className="font-semibold text-purple-800">
                                        {tenant.dienThoai}
                                    </span>
                                </div>

                                {/* Call Status */}
                                <div className="flex items-center justify-between p-3 bg-gradient-to-br from-emerald-50 to-green-50 rounded-lg border border-emerald-100">
                                    <div className="flex items-center gap-2">
                                        <div className={`w-3 h-3 rounded-full ${
                                            currentCall?.status === 'in-progress' ? 'bg-green-500 animate-pulse' :
                                            currentCall?.status === 'ringing' ? 'bg-yellow-500 animate-pulse' :
                                            currentCall?.status === 'completed' ? 'bg-green-500' :
                                            ['failed', 'busy', 'no-answer'].includes(currentCall?.status || '') ? 'bg-red-500' :
                                            'bg-blue-500 animate-pulse'
                                        }`}></div>
                                        <span className="text-emerald-600 font-medium">
                                            {language === 'vi' ? 'Trạng thái:' : 'Status:'}
                                        </span>
                                    </div>
                                    <span className={`font-semibold ${
                                        getCallStatusDisplay().color === 'green' ? 'text-green-700' :
                                        getCallStatusDisplay().color === 'red' ? 'text-red-700' :
                                        getCallStatusDisplay().color === 'yellow' ? 'text-yellow-700' :
                                        getCallStatusDisplay().color === 'orange' ? 'text-orange-700' :
                                        'text-blue-700'
                                    }`}>
                                        {getCallStatusDisplay().text}
                                    </span>
                                </div>

                                {/* Call Duration */}
                                {currentCall && (
                                    <div className="flex items-center justify-between p-3 bg-gradient-to-br from-blue-50 to-indigo-50 rounded-lg border border-blue-100">
                                        <div className="flex items-center gap-2">
                                            <Calendar className="h-4 w-4 text-blue-600" />
                                            <span className="text-blue-600 font-medium">
                                                {currentCall.duration 
                                                    ? (language === 'vi' ? 'Thời lượng:' : 'Duration:')
                                                    : (language === 'vi' ? 'Bắt đầu lúc:' : 'Started at:')
                                                }
                                            </span>
                                        </div>
                                        <span className="font-semibold text-blue-800">
                                            {currentCall.duration 
                                                ? `${Math.floor(currentCall.duration / 60)}:${String(currentCall.duration % 60).padStart(2, '0')}`
                                                : currentCall.startTime.toLocaleTimeString()
                                            }
                                        </span>
                                    </div>
                                )}

                                {/* Call ID for reference */}
                                {currentCall?.callId && (
                                    <div className="flex items-center justify-between p-3 bg-gradient-to-br from-gray-50 to-slate-50 rounded-lg border border-gray-100">
                                        <div className="flex items-center gap-2">
                                            <span className="text-gray-600 font-medium">
                                                {language === 'vi' ? 'Mã cuộc gọi:' : 'Call ID:'}
                                            </span>
                                        </div>
                                        <span className="font-mono text-sm text-gray-700">
                                            {currentCall.callId.slice(-8)}
                                        </span>
                                    </div>
                                )}
                            </div>
                        </div>
                    </div>

                    <DialogFooter className="gap-3">
                        {currentCall && !['completed', 'failed', 'busy', 'no-answer'].includes(currentCall.status) && (
                            <Button 
                                onClick={handleTerminateCall}
                                variant="destructive"
                                className="rounded-xl px-6 py-2 bg-gradient-to-r from-red-500 to-rose-500 hover:from-red-600 hover:to-rose-600 text-white font-semibold"
                            >
                                <PhoneOff className="h-4 w-4 mr-2" />
                                {language === 'vi' ? 'Kết thúc cuộc gọi' : 'End Call'}
                            </Button>
                        )}
                        
                        <Button 
                            onClick={() => {
                                setPhoneCallDialogOpen(false);
                                if (['completed', 'failed', 'busy', 'no-answer'].includes(currentCall?.status || '')) {
                                    setCurrentCall(null);
                                    if (callStatusPollingInterval) {
                                        clearInterval(callStatusPollingInterval);
                                        setCallStatusPollingInterval(null);
                                    }
                                }
                            }}
                            variant="outline"
                            className="rounded-xl px-6 py-2 border-2 border-gray-200 hover:border-gray-300 hover:bg-gray-50 text-gray-700 font-semibold"
                        >
                            {['completed', 'failed', 'busy', 'no-answer'].includes(currentCall?.status || '') 
                                ? (language === 'vi' ? 'Đóng' : 'Close')
                                : (language === 'vi' ? 'Thu nhỏ' : 'Minimize')
                            }
                        </Button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>
            
            {toast && toast.message && <Toast {...toast} onClose={removeToast} />}
        </>
    )
}