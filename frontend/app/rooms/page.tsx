"use client";

import MainLayout from "@/components/main-layout";
import RoomManagementLayout from "@/module/QuanLyPhong/components/room-management-layout";
import { useAuthGuard } from "@/hook/useAuthGuard";
import PageLoader from "@/components/page-loader";

export default function RoomsPage() {
    const { isAuthenticated, isLoading } = useAuthGuard();

    // Show loading during hydration
    if (isLoading) {
        return <PageLoader />;
    }

    // Đang chuyển hướng tới trang đăng nhập
    if (!isAuthenticated) {
        return <PageLoader />;
    }

    return (
        <MainLayout>
            <RoomManagementLayout />
        </MainLayout>
    )
}