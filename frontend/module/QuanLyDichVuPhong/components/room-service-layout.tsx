"use client"

import { useState } from "react";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Toast, ToastContainer } from "@/components/toast";
import { useToast } from "@/hook/useToast";
import { useAuthGuard } from "@/hook/useAuthGuard";
import { useLanguageStore } from "@/zustand/language-tranlator";
import { useCan } from "@/zustand/permission-store";
import { Building2, Settings, Zap } from "lucide-react";
import ServiceCatalog from "./service-catalog";
import UtilityUsageLayout from "./utility-usage-layout";

export default function RoomServiceManagementLayout() {
    const { isAuthenticated } = useAuthGuard();
    const { language } = useLanguageStore();
    const { toast, removeToast } = useToast();
    const canViewServices = useCan("services.read");
    const canViewUsage = useCan("usage.read");
    const [selectedTab, setActiveTab] = useState<string | null>(null);
    // Mặc định chọn tab mà người dùng được phép xem.
    const defaultTab = !canViewServices && canViewUsage ? "usage" : "pricing";
    const activeTab = selectedTab === "pricing" && !canViewServices && canViewUsage ? "usage"
        : selectedTab === "usage" && !canViewUsage && canViewServices ? "pricing"
        : (selectedTab ?? defaultTab);

    if (!isAuthenticated) {
        return (
            <div className="flex min-h-64 items-center justify-center px-4">
                <p className="text-gray-600">{language === "vi" ? "Đang xác thực..." : "Authenticating..."}</p>
            </div>
        );
    }

    return (
        <div className="flex min-w-0 flex-col gap-8 px-4 pb-8 pt-8 lg:px-6">
            <div className="rounded-2xl border border-blue-100 bg-gradient-to-r from-blue-50 to-indigo-50 p-6">
                <div className="flex items-center gap-4">
                    <div className="rounded-xl bg-gradient-to-br from-blue-500 to-indigo-600 p-3 shadow-lg">
                        <Building2 className="h-8 w-8 text-white" />
                    </div>
                    <div>
                        <h1 className="text-3xl font-bold tracking-tight text-gray-900">
                            {language === "vi" ? "Quản lý dịch vụ phòng" : "Room Service Management"}
                        </h1>
                        <p className="text-lg text-gray-600">
                            {language === "vi" ? "Quản lý danh mục dịch vụ và chỉ số tiêu thụ" : "Manage the service catalog and consumption readings"}
                        </p>
                    </div>
                </div>
            </div>
            <Tabs value={activeTab} onValueChange={setActiveTab} className="w-full">
                <TabsList className={`grid w-full ${canViewServices && canViewUsage ? "grid-cols-2" : "grid-cols-1"}`}>
                    {canViewServices && (
                        <TabsTrigger value="pricing" className="flex items-center gap-2">
                            <Settings className="h-4 w-4" />
                            {language === "vi" ? "Danh mục dịch vụ" : "Service catalog"}
                        </TabsTrigger>
                    )}
                    {canViewUsage && (
                        <TabsTrigger value="usage" className="flex items-center gap-2">
                            <Zap className="h-4 w-4" />
                            {language === "vi" ? "Chỉ số sử dụng" : "Usage readings"}
                        </TabsTrigger>
                    )}
                </TabsList>
                {canViewServices && <TabsContent value="pricing" className="mt-6"><ServiceCatalog /></TabsContent>}
                {canViewUsage && <TabsContent value="usage" className="mt-6"><UtilityUsageLayout /></TabsContent>}
            </Tabs>
            {toast && (
                <ToastContainer>
                    <Toast type={toast.type} message={toast.message} onClose={removeToast} />
                </ToastContainer>
            )}
        </div>
    );
}
