from shop import Order


def checkout(order: Order) -> None:
    from shop.payments import charge

    charge(order)
